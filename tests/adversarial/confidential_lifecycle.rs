//! Adversarial coverage for the confidential lifecycle's terminal routes.
//!
//! `docs/TERMINAL_ROUTES.md` audits eleven ways a quote can end. The ones that
//! need a *prepared* vault are executed against a real validator by
//! `scripts/run-m4-integrated-settlement.sh`, because LiteSVM has no ZK ElGamal
//! Proof program and cannot configure a confidential account at all.
//!
//! Everything else belongs here, where it runs in milliseconds on every save:
//! who may call the withdrawal, in what state, and what happens to a
//! confidential quote that ends without ever being prepared.
//!
//! Every negative test asserts four things, not one — the named reason, and that
//! the bond, the cash and the quote status are all exactly where they were.

use anchor_lang::{prelude::Pubkey, InstructionData, ToAccountMetas};
use solana_signer::Signer;
use veil_settlement::state::QuoteStatus;
use veil_tests::{
    assert_failed_with,
    dvp::{
        close_quote_ix, vault_pda, withdraw_confidential_escrow_ix, Balances, Dvp,
        WithdrawContexts, DEFAULT_TTL, QUOTE_BONDS, SELLER_BONDS,
    },
    token_2022_id,
};

const QID: [u8; 32] = [0xA7u8; 32];

/// Placeholder proof contexts. Every test here is refused before any of them is
/// read, which is itself part of what is being asserted.
fn contexts() -> WithdrawContexts {
    WithdrawContexts {
        equality: Pubkey::new_from_array([0x11u8; 32]),
        range: Pubkey::new_from_array([0x12u8; 32]),
        zero_balance: Pubkey::new_from_array([0x13u8; 32]),
    }
}

const SOME_AMOUNT: u64 = 1_000_000;

fn accepted_confidential() -> Dvp {
    let mut d = Dvp::new();
    d.create_quote_confidential(QID).expect("create failed");
    d.accept_quote(QID).expect("accept failed");
    d
}

/// Assert a rejection changed nothing at all.
fn assert_inert(d: &Dvp, before: (Balances, QuoteStatus)) {
    assert_eq!(d.snapshot(&QID), before.0, "a refused call moved a balance");
    assert_eq!(
        d.read_quote(&QID).status,
        before.1,
        "a refused call changed the quote status"
    );
}

fn state(d: &Dvp) -> (Balances, QuoteStatus) {
    (d.snapshot(&QID), d.read_quote(&QID).status)
}

// ------------------------------------------------- withdrawal authorisation --

/// INV-04: the residual is the buyer's money and nobody else's.
#[test]
fn only_the_buyer_may_withdraw_the_residual() {
    let mut d = accepted_confidential();
    d.expire(QID).ok();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");
    let before = state(&d);

    let seller = d.seller.insecure_clone();
    let ix = withdraw_confidential_escrow_ix(
        &seller.pubkey(),
        &d.quote_key(&QID),
        &d.cash_mint,
        &d.seller_cash,
        contexts(),
        SOME_AMOUNT,
        [0u8; 36],
    );
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("the seller must not withdraw the buyer's residual");
    assert_failed_with(&err, "NotBuyer");
    assert_inert(&d, before);
}

/// INV-06: while the quote is live the escrow is the seller's assurance that
/// the cash is real. Withdrawing it early would remove that assurance.
#[test]
fn a_live_quote_cannot_have_its_escrow_withdrawn() {
    let mut d = accepted_confidential();
    let before = state(&d);
    assert_eq!(before.1, QuoteStatus::Accepted);

    let buyer = d.buyer.insecure_clone();
    let ix = withdraw_confidential_escrow_ix(
        &buyer.pubkey(),
        &d.quote_key(&QID),
        &d.cash_mint,
        &d.buyer_cash,
        contexts(),
        SOME_AMOUNT,
        [0u8; 36],
    );
    let err = d
        .env
        .send(&[ix], &buyer, &[])
        .expect_err("a live quote must be refused");
    assert_failed_with(&err, "QuoteNotTerminal");
    assert_inert(&d, before);
}

/// The two settlement paths must not be confusable. A public quote's cash vault
/// holds a plain `u64` and belongs to `reclaim_escrow`.
#[test]
fn a_public_quote_cannot_use_the_confidential_withdrawal() {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("create failed");
    d.accept_quote(QID).expect("accept failed");
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");
    let before = state(&d);

    let buyer = d.buyer.insecure_clone();
    let ix = withdraw_confidential_escrow_ix(
        &buyer.pubkey(),
        &d.quote_key(&QID),
        &d.cash_mint,
        &d.buyer_cash,
        contexts(),
        SOME_AMOUNT,
        [0u8; 36],
    );
    let err = d
        .env
        .send(&[ix], &buyer, &[])
        .expect_err("a public quote must be refused");
    assert_failed_with(&err, "WrongSettlementMode");
    assert_inert(&d, before);
}

/// INV-09: the payout can only land somewhere the buyer owns. This is the check
/// that stops a redirected withdrawal.
#[test]
fn the_residual_cannot_be_redirected_to_another_account() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");
    let before = state(&d);

    let buyer = d.buyer.insecure_clone();
    // The seller's own cash account: a real, valid token account of the right
    // mint — and the wrong owner.
    let ix = withdraw_confidential_escrow_ix(
        &buyer.pubkey(),
        &d.quote_key(&QID),
        &d.cash_mint,
        &d.seller_cash,
        contexts(),
        SOME_AMOUNT,
        [0u8; 36],
    );
    let err = d
        .env
        .send(&[ix], &buyer, &[])
        .expect_err("a foreign destination must be refused");
    assert_failed_with(&err, "TokenAccountOwnerMismatch");
    assert_inert(&d, before);
}

/// INV-08: the vault is derived from `(quote, cash_mint)`. Substituting another
/// vault — including the *bond* vault of this same quote — must not resolve.
#[test]
fn a_substituted_vault_does_not_resolve() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");
    let before = state(&d);

    let buyer = d.buyer.insecure_clone();
    let quote = d.quote_key(&QID);
    // Built by hand so the vault can be wrong; the helper always derives it.
    let ix = anchor_lang::solana_program::instruction::Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::WithdrawConfidentialEscrow {
            args: veil_settlement::instructions::ConfidentialWithdrawArgs {
                amount: SOME_AMOUNT,
                new_decryptable_available_balance: [0u8; 36],
            },
        }
        .data(),
        veil_settlement::accounts::WithdrawConfidentialEscrow {
            buyer: buyer.pubkey(),
            quote,
            cash_mint: d.cash_mint,
            // The bond vault, not the cash vault.
            cash_vault: vault_pda(&quote, &d.bond_mint),
            destination: d.buyer_cash,
            equality_proof_context: contexts().equality,
            range_proof_context: contexts().range,
            zero_balance_proof_context: contexts().zero_balance,
            token_program: token_2022_id(),
        }
        .to_account_metas(None),
    );
    let err = d
        .env
        .send(&[ix], &buyer, &[])
        .expect_err("a substituted vault must be refused");
    assert_failed_with(&err, "ConstraintSeeds");
    assert_inert(&d, before);
}

/// A confidential quote that was never prepared has an ordinary token account
/// as its cash vault. Asking to withdraw a confidential balance from it must
/// say so, rather than misreading uninitialised bytes.
#[test]
fn an_unprepared_vault_has_no_confidential_balance_to_withdraw() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");
    let before = state(&d);

    let buyer = d.buyer.insecure_clone();
    let ix = withdraw_confidential_escrow_ix(
        &buyer.pubkey(),
        &d.quote_key(&QID),
        &d.cash_mint,
        &d.buyer_cash,
        contexts(),
        SOME_AMOUNT,
        [0u8; 36],
    );
    let err = d
        .env
        .send(&[ix], &buyer, &[])
        .expect_err("an unprepared vault must be refused");
    assert_failed_with(&err, "NotAConfidentialAccount");
    assert_inert(&d, before);
}

/// A zero withdrawal would burn a transaction and prove nothing.
#[test]
fn a_zero_withdrawal_is_refused() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");
    let before = state(&d);

    let buyer = d.buyer.insecure_clone();
    let ix = withdraw_confidential_escrow_ix(
        &buyer.pubkey(),
        &d.quote_key(&QID),
        &d.cash_mint,
        &d.buyer_cash,
        contexts(),
        0,
        [0u8; 36],
    );
    let err = d
        .env
        .send(&[ix], &buyer, &[])
        .expect_err("a zero withdrawal must be refused");
    assert_failed_with(&err, "ZeroCashAmount");
    assert_inert(&d, before);
}

// ------------------------------------------------------- terminal routes ----

/// Route 2 of `docs/TERMINAL_ROUTES.md`: once the buyer has accepted, the seller
/// can no longer cancel unilaterally. The way out is expiry.
#[test]
fn an_accepted_confidential_quote_cannot_be_cancelled() {
    let mut d = accepted_confidential();
    let before = state(&d);
    let err = d
        .cancel(QID)
        .expect_err("cancelling an accepted quote must be refused");
    assert_failed_with(&err, "InvalidQuoteStatus");
    assert_inert(&d, before);
}

/// Route 5: a confidential quote that expires **before** being prepared unwinds
/// exactly like a public one — the cash vault is still an ordinary token
/// account. This is the path that must keep working, and the reason
/// `reclaim_escrow`'s new guard is conditional rather than a blanket refusal for
/// confidential quotes.
#[test]
fn an_unprepared_confidential_quote_unwinds_completely() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");

    d.reclaim_bond(QID).expect("seller reclaims the bond");
    d.reclaim_cash(QID).expect("buyer reclaims the cash vault");

    assert_eq!(
        d.env.balance(&d.seller_bond),
        SELLER_BONDS,
        "the seller must get every bond back"
    );
    assert_eq!(
        d.env.balance_opt(&d.bond_vault(&QID)),
        None,
        "bond vault closed"
    );
    assert_eq!(
        d.env.balance_opt(&d.cash_vault(&QID)),
        None,
        "cash vault closed"
    );

    d.close(QID).expect("close_quote");
    assert!(!d.quote_exists(QID), "the quote account must be closed");
}

/// INV-19 on the confidential path: expiry moves no tokens, so it can never be
/// blocked by anything — not the policy, not a missing proof, not a revoked
/// participant.
#[test]
fn expiry_of_a_confidential_quote_moves_nothing() {
    let mut d = accepted_confidential();
    let before = d.snapshot(&QID);
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");

    assert_eq!(d.snapshot(&QID), before, "expiry must move no tokens");
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Expired);
}

/// `close_quote` must refuse while a vault is still open, or "closed" would be
/// a claim about nothing.
#[test]
fn a_quote_with_open_vaults_cannot_be_closed() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");

    let seller = d.seller.insecure_clone();
    let ix = close_quote_ix(
        &seller.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &d.cash_mint,
    );
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("open vaults must block closure");
    assert_failed_with(&err, "VaultStillOpen");
    assert!(d.quote_exists(QID));
    assert_eq!(
        d.env.balance(&d.bond_vault(&QID)),
        QUOTE_BONDS,
        "the bond must still be escrowed"
    );
}

/// The fixture's TTL must stay inside the protocol bounds, or every test above
/// would start failing for the wrong reason.
#[test]
fn the_confidential_fixture_ttl_is_within_bounds() {
    let d = accepted_confidential();
    let ttl = d.read_quote(&QID).expiry - d.read_quote(&QID).created_at;
    assert_eq!(ttl, DEFAULT_TTL);
    assert!(ttl >= veil_settlement::constants::MIN_QUOTE_TTL_SECONDS);
    assert!(ttl <= veil_settlement::constants::MAX_QUOTE_TTL_SECONDS);
}
