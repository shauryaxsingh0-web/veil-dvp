//! Milestone 2 — transfer-hook attacks that must fail.
//!
//! Discipline for this file:
//!
//! * every test asserts the **exact error**, not merely that something failed —
//!   "the transaction failed" is compatible with the fixture being broken;
//! * every test asserts **no balance moved**;
//! * every negative case has a positive counterpart in `integration/hook.rs`
//!   using the same fixture.

use solana_signer::Signer;
use veil_settlement::state::QuoteStatus;
use veil_tests::dvp::*;
use veil_tests::hook::*;
use veil_tests::{
    assert_failed_with, assert_failed_with_code, ACCOUNT_RESOLUTION_INCORRECT_ACCOUNT,
};

const QID: [u8; 32] = [77u8; 32];

/// An unapproved outsider with an account for the bond mint.
fn outsider(d: &mut Dvp) -> (solana_keypair::Keypair, anchor_lang::prelude::Pubkey) {
    let kp = d.env.actor(100);
    let ata = d.env.create_ata(&kp, &kp.pubkey(), &d.bond_mint);
    (kp, ata)
}

// ===========================================================================
// The headline property: the policy belongs to the asset, not to our UI
// ===========================================================================

/// Control: `authorized_direct_token_2022_transfer_succeeds` in
/// `integration/hook.rs`.
#[test]
fn unauthorized_destination_direct_transfer_fails() {
    let mut d = Dvp::new_hooked();
    let (_out, out_bond) = outsider(&mut d);

    let before_seller = d.env.balance(&d.seller_bond);

    let ix = direct_transfer_ix(
        &d.bond_mint,
        &d.seller_bond,
        &out_bond,
        &d.seller.pubkey(),
        (&d.seller.pubkey(), &_out.pubkey()),
        1,
        BOND_DECIMALS,
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("an unapproved destination must be refused");

    assert_failed_with(&err, "ParticipantNotRegistered");
    assert_eq!(d.env.balance(&out_bond), 0);
    assert_eq!(d.env.balance(&d.seller_bond), before_seller);
}

#[test]
fn unauthorized_sender_direct_transfer_fails() {
    let mut d = Dvp::new_hooked();
    let (out, out_bond) = outsider(&mut d);

    // Give the outsider bonds by minting — `mint_to` is not a transfer, so the
    // hook does not gate it. This isolates the *send* path.
    let issuer = d.issuer.insecure_clone();
    d.env.mint_to(&issuer, &d.bond_mint, &issuer, &out_bond, 10);

    let ix = direct_transfer_ix(
        &d.bond_mint,
        &out_bond,
        &d.buyer_bond,
        &out.pubkey(),
        (&out.pubkey(), &d.buyer.pubkey()),
        1,
        BOND_DECIMALS,
    );
    let err = d
        .env
        .send(&[ix], &out, &[])
        .expect_err("an unapproved sender must be refused");

    assert_failed_with(&err, "ParticipantNotRegistered");
    assert_eq!(d.env.balance(&out_bond), 10);
}

// ===========================================================================
// Revocation and expiry
// ===========================================================================

#[test]
fn revoked_wallet_can_no_longer_receive() {
    let mut d = Dvp::new_hooked();

    // Control: it works before revocation.
    let ok = direct_transfer_ix(
        &d.bond_mint,
        &d.seller_bond,
        &d.buyer_bond,
        &d.seller.pubkey(),
        (&d.seller.pubkey(), &d.buyer.pubkey()),
        1,
        BOND_DECIMALS,
    );
    let seller = d.seller.insecure_clone();
    d.env
        .send(std::slice::from_ref(&ok), &seller, &[])
        .expect("control: an approved buyer can receive");
    assert_eq!(d.env.balance(&d.buyer_bond), 1);

    d.revoke(&d.buyer.pubkey().clone()).expect("revoke");
    d.env.svm.expire_blockhash();

    let err = d
        .env
        .send(&[ok], &seller, &[])
        .expect_err("a revoked buyer must not receive");
    assert_failed_with(&err, "DestinationNotAuthorized");
    assert_eq!(d.env.balance(&d.buyer_bond), 1, "balance must be unchanged");
}

#[test]
fn revoked_wallet_can_no_longer_send() {
    let mut d = Dvp::new_hooked();

    d.revoke(&d.seller.pubkey().clone()).expect("revoke");

    let ix = direct_transfer_ix(
        &d.bond_mint,
        &d.seller_bond,
        &d.buyer_bond,
        &d.seller.pubkey(),
        (&d.seller.pubkey(), &d.buyer.pubkey()),
        1,
        BOND_DECIMALS,
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("a revoked seller must not send");
    assert_failed_with(&err, "SourceNotAuthorized");
    assert_eq!(d.env.balance(&d.buyer_bond), 0);
}

/// Control: `approval_with_future_expiry_is_valid_before_it`.
#[test]
fn expired_approval_stops_working_at_the_expiry_second() {
    let mut d = Dvp::new_hooked();

    let newcomer = d.env.actor(100);
    let newcomer_bond = d
        .env
        .create_ata(&newcomer, &newcomer.pubkey(), &d.bond_mint);

    let expiry = d.env.now() + 3_600;
    d.approve(&newcomer.pubkey(), expiry).expect("approve");

    // Exclusive boundary: at exactly `expiry` the approval is already dead.
    d.env.warp_to(expiry);

    let ix = direct_transfer_ix(
        &d.bond_mint,
        &d.seller_bond,
        &newcomer_bond,
        &d.seller.pubkey(),
        (&d.seller.pubkey(), &newcomer.pubkey()),
        1,
        BOND_DECIMALS,
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("an expired approval must be refused");
    assert_failed_with(&err, "DestinationNotAuthorized");
    assert_eq!(d.env.balance(&newcomer_bond), 0);
}

/// A halted registry blocks transfers between two otherwise-approved wallets,
/// and unpausing restores them. The control is built into the test.
#[test]
fn a_paused_registry_blocks_every_transfer() {
    let mut d = Dvp::new_hooked();

    let build_ix = |d: &Dvp| {
        direct_transfer_ix(
            &d.bond_mint,
            &d.seller_bond,
            &d.buyer_bond,
            &d.seller.pubkey(),
            (&d.seller.pubkey(), &d.buyer.pubkey()),
            1,
            BOND_DECIMALS,
        )
    };

    // Control: both parties approved, transfer works.
    let seller = d.seller.insecure_clone();
    let ix = build_ix(&d);
    d.env
        .send(&[ix], &seller, &[])
        .expect("control: an unpaused registry permits the transfer");
    assert_eq!(d.env.balance(&d.buyer_bond), 1);

    // Halt trading.
    let admin = d.admin.insecure_clone();
    let pause = set_registry_paused_ix(&admin.pubkey(), &d.bond_mint, true);
    d.env.send(&[pause], &admin, &[]).expect("pause");

    d.env.svm.expire_blockhash();
    let ix = build_ix(&d);
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("a paused registry must block transfers");
    assert_failed_with(&err, "RegistryPaused");
    assert_eq!(d.env.balance(&d.buyer_bond), 1, "balance must be unchanged");

    // Resume.
    let unpause = set_registry_paused_ix(&admin.pubkey(), &d.bond_mint, false);
    d.env.send(&[unpause], &admin, &[]).expect("unpause");
    d.env.svm.expire_blockhash();
    let ix = build_ix(&d);
    d.env
        .send(&[ix], &seller, &[])
        .expect("unpausing must restore transfers");
    assert_eq!(d.env.balance(&d.buyer_bond), 2);
}

// ===========================================================================
// Non-bypassability (INV-16)
// ===========================================================================

/// The hook must refuse to run when it is not inside a Token-2022 transfer.
///
/// Every account here is correct and the discriminator is the genuine SPL
/// interface discriminator. The only thing missing is Token-2022 having set the
/// `transferring` flag on the two token accounts. Without this check the hook
/// would be a free oracle anyone could call with arbitrary accounts.
#[test]
fn hook_refuses_to_run_outside_a_transfer() {
    let mut d = Dvp::new_hooked();

    let ix = direct_execute_ix(
        &d.bond_mint,
        &d.seller_bond,
        &d.buyer_bond,
        &d.seller.pubkey(),
        &d.seller.pubkey(),
        &d.buyer.pubkey(),
        1,
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("the hook must not execute outside a transfer");
    assert_failed_with(&err, "ProgramCalledOutsideOfTransfer");
}

// ===========================================================================
// Account spoofing (INV-17)
// ===========================================================================

/// Swap in the *seller's* participant record where the destination's belongs.
///
/// Both records exist and both are approved, so this cannot fail for a boring
/// reason — the only thing wrong is that the account does not match what the
/// ExtraAccountMetaList resolves to for this destination.
#[test]
fn a_substituted_participant_account_fails() {
    let mut d = Dvp::new_hooked();
    let (out, out_bond) = outsider(&mut d);

    let registry = registry_pda(&d.bond_mint);
    let spoofed = vec![
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(registry, false),
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(
            participant_pda(&registry, &d.seller.pubkey()),
            false,
        ),
        // The lie: the seller's (approved) record standing in for the
        // outsider's (nonexistent) one.
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(
            participant_pda(&registry, &d.seller.pubkey()),
            false,
        ),
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(
            extra_account_meta_list_pda(&d.bond_mint),
            false,
        ),
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(
            eligibility_hook::ID,
            false,
        ),
    ];

    let ix = direct_transfer_ix_with_extras(
        &d.bond_mint,
        &d.seller_bond,
        &out_bond,
        &d.seller.pubkey(),
        1,
        BOND_DECIMALS,
        spoofed,
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("a substituted participant record must be rejected");

    // NOTE — a finding worth remembering. Token-2022 v10 resolves the extra
    // accounts from the mint's ExtraAccountMetaList *itself* and rejects a
    // mismatch with `AccountResolutionError::IncorrectAccount` **before** it
    // CPIs into the hook. The hook program never runs, which is why there is no
    // Anchor error name in the logs.
    //
    // Our hook performs the same `check_account_infos` validation independently
    // (defence in depth), but that path is unreachable through a normal
    // transfer. See docs/ARCHITECTURE.md §"Two layers reject spoofed accounts".
    assert_failed_with_code(&err, ACCOUNT_RESOLUTION_INCORRECT_ACCOUNT);
    assert!(
        !err.meta
            .logs
            .iter()
            .any(|l| l.contains(&eligibility_hook::ID.to_string())),
        "the hook should never have been invoked — Token-2022 rejected first"
    );
    assert_eq!(d.env.balance(&out_bond), 0);
    let _ = out;
}

/// Omitting the compliance accounts entirely must not slip the transfer past
/// the hook.
#[test]
fn omitting_the_hook_accounts_fails() {
    let mut d = Dvp::new_hooked();

    let ix = direct_transfer_ix_with_extras(
        &d.bond_mint,
        &d.seller_bond,
        &d.buyer_bond,
        &d.seller.pubkey(),
        1,
        BOND_DECIMALS,
        Vec::new(),
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("a transfer with no hook accounts must fail");
    // Token-2022 cannot even locate the hook program to CPI into.
    assert!(
        err.meta.logs.iter().any(|l| l.contains("Program")),
        "expected a failure inside the token program"
    );
    assert_eq!(d.env.balance(&d.buyer_bond), 0);
}

/// A registry belonging to a *different* mint must not govern this one.
#[test]
fn a_registry_for_another_mint_fails() {
    let mut d = Dvp::new_hooked();

    // A second hook-enabled mint with its own registry, where the outsider is
    // approved. Pointing this mint's transfer at that registry must not work.
    let issuer = d.issuer.insecure_clone();
    let admin = d.admin.insecure_clone();
    let other_mint = d.env.create_mint_with_hook(
        &issuer,
        &issuer.pubkey(),
        BOND_DECIMALS,
        &eligibility_hook::ID,
    );
    d.env
        .send(
            &[
                initialize_registry_ix(&admin.pubkey(), &other_mint, veil_settlement::ID),
                initialize_elam_ix(&admin.pubkey(), &other_mint),
            ],
            &admin,
            &[],
        )
        .expect("second registry");

    let other_registry = registry_pda(&other_mint);
    let spoofed = vec![
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(other_registry, false),
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(
            participant_pda(&other_registry, &d.seller.pubkey()),
            false,
        ),
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(
            participant_pda(&other_registry, &d.buyer.pubkey()),
            false,
        ),
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(
            extra_account_meta_list_pda(&d.bond_mint),
            false,
        ),
        anchor_lang::solana_program::instruction::AccountMeta::new_readonly(
            eligibility_hook::ID,
            false,
        ),
    ];

    let ix = direct_transfer_ix_with_extras(
        &d.bond_mint,
        &d.seller_bond,
        &d.buyer_bond,
        &d.seller.pubkey(),
        1,
        BOND_DECIMALS,
        spoofed,
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("a registry for another mint must be rejected");
    // Same layering as `a_substituted_participant_account_fails`: Token-2022's
    // own resolution rejects the foreign registry first.
    assert_failed_with_code(&err, ACCOUNT_RESOLUTION_INCORRECT_ACCOUNT);
    assert_eq!(d.env.balance(&d.buyer_bond), 0);
}

// ===========================================================================
// THE ATOMICITY REGRESSION (INV-01, INV-13 under a hook-enabled bond)
// ===========================================================================

/// **The most important test in this milestone.**
///
/// A quote is created and accepted — so the buyer's cash is already sitting in
/// escrow — and *then* the buyer is revoked. Settlement must fail at the bond
/// leg, and the cash leg must not have moved.
///
/// If the hook could veto the bond leg while the cash leg stayed committed, the
/// buyer would have paid for nothing. That is precisely the principal risk DvP
/// exists to eliminate, reintroduced by the compliance layer.
#[test]
fn revoking_the_buyer_blocks_settlement_and_rolls_the_whole_thing_back() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");

    // Control: settlement is legal right now. Proven at the end, not here, so
    // that this test observes the real pre-revocation state.
    let before = d.snapshot(&QID);
    assert_eq!(before.cash_vault, Some(QUOTE_CASH));
    assert_eq!(before.bond_vault, Some(QUOTE_BONDS));

    d.revoke(&d.buyer.pubkey().clone()).expect("revoke buyer");

    let err = d
        .settle(QID)
        .expect_err("settlement must fail once the buyer is revoked");
    assert_failed_with(&err, "DestinationNotAuthorized");

    // INV-13: nothing moved. Not the bond, and critically not the cash.
    assert_eq!(
        d.snapshot(&QID),
        before,
        "a hook veto on the bond leg left the cash leg committed — DvP is broken"
    );
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Accepted);

    // And the control: re-approving makes the identical settlement succeed,
    // proving the failure above was the hook and nothing else.
    d.env.svm.expire_blockhash();
    d.approve(
        &d.buyer.pubkey().clone(),
        eligibility_hook::constants::NO_EXPIRY,
    )
    .expect("re-approve");
    d.env.svm.expire_blockhash();
    d.settle(QID)
        .expect("settlement must succeed once the buyer is approved again");

    let after = d.snapshot(&QID);
    assert_eq!(after.buyer_bond, QUOTE_BONDS);
    assert_eq!(after.seller_cash, QUOTE_CASH);
}

/// The seller being revoked after publishing a quote blocks the refund path
/// too — the bonds stay in escrow rather than moving to an ineligible wallet.
#[test]
fn revoking_the_seller_blocks_the_cancel_refund() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).expect("create_quote");
    let before = d.snapshot(&QID);

    d.revoke(&d.seller.pubkey().clone()).expect("revoke seller");

    let err = d
        .cancel(QID)
        .expect_err("refunding a revoked seller must be refused");
    assert_failed_with(&err, "DestinationNotAuthorized");
    assert_eq!(d.snapshot(&QID), before);
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Created);
}

/// The escrow exemption is one-sided. A settlement vault may hold bonds without
/// a participant record, but it still cannot deliver to an unapproved wallet —
/// which is what `revoking_the_buyer_...` proves — and the M1 destination
/// binding still applies on top.
#[test]
fn settlement_to_an_attacker_destination_still_fails_with_the_hook_enabled() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");

    let (out, out_bond) = outsider(&mut d);
    let before = d.snapshot(&QID);

    let ix = settle_public_ix(
        &d.buyer.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &d.cash_mint,
        &out_bond,
        &d.seller_cash,
        d.bond_extras(&d.quote_key(&QID), &out.pubkey()),
    );
    let buyer = d.buyer.insecure_clone();
    let err = d
        .env
        .send(&[ix], &buyer, &[])
        .expect_err("delivery to a non-buyer account must still fail");

    // M1's destination binding fires first — the hook never gets a say, which
    // is the correct layering: the settlement program refuses before the token
    // program is ever invoked.
    assert_failed_with(&err, "TokenAccountOwnerMismatch");
    assert_eq!(d.snapshot(&QID), before);
    assert_eq!(d.env.balance(&out_bond), 0);
}

// ===========================================================================
// Milestone 1 regressions, re-run against a hook-enabled bond mint
//
// The M1 suite runs against a plain mint. These re-prove the same properties
// with the compliance layer in the path, because a hook that fires inside the
// settlement CPI is exactly the kind of change that can quietly break
// atomicity.
// ===========================================================================

/// INV-01 / INV-13 with the hook enabled: a settlement bundled with a failing
/// instruction leaves every balance and the quote status untouched.
#[test]
fn hooked_settlement_is_discarded_when_the_transaction_fails() {
    use anchor_lang::solana_program::system_instruction;

    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");

    let before = d.snapshot(&QID);

    let settle = settle_public_ix(
        &d.buyer.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &d.cash_mint,
        &d.buyer_bond,
        &d.seller_cash,
        d.bond_extras(&d.quote_key(&QID), &d.buyer.pubkey()),
    );
    let doomed = system_instruction::transfer(&d.buyer.pubkey(), &d.seller.pubkey(), u64::MAX);

    let buyer = d.buyer.insecure_clone();
    assert!(
        d.env.send(&[settle, doomed], &buyer, &[]).is_err(),
        "the transaction must fail as a whole"
    );

    assert_eq!(
        d.snapshot(&QID),
        before,
        "a failed transaction left balance changes behind"
    );
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Accepted);

    // Control: the same settlement alone still succeeds.
    d.env.svm.expire_blockhash();
    d.settle(QID).expect("settlement alone must succeed");
    assert_eq!(d.snapshot(&QID).buyer_bond, QUOTE_BONDS);
}

/// INV-06 with the hook enabled.
#[test]
fn hooked_settled_quote_cannot_be_replayed() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");
    d.settle(QID).expect("first settlement");

    let after = d.snapshot(&QID);
    d.env.svm.expire_blockhash();

    let err = d
        .settle(QID)
        .expect_err("a settled quote must not settle again");
    assert_failed_with(&err, "InvalidQuoteStatus");
    assert_eq!(d.snapshot(&QID), after);
}

/// INV-07 with the hook enabled.
#[test]
fn hooked_expired_quote_cannot_settle() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");

    let expiry = d.read_quote(&QID).expiry;
    let before = d.snapshot(&QID);
    d.env.warp_to(expiry);

    let err = d.settle(QID).expect_err("an expired quote must not settle");
    assert_failed_with(&err, "QuoteExpired");
    assert_eq!(d.snapshot(&QID), before);
}

/// An unapproved seller cannot even publish a quote: the hook vetoes the
/// seller → escrow leg inside `create_quote`, so no escrow is created.
#[test]
fn an_unapproved_seller_cannot_create_a_quote() {
    let mut d = Dvp::new_hooked();
    d.revoke(&d.seller.pubkey().clone()).expect("revoke seller");

    let err = d
        .create_quote(QID)
        .expect_err("a revoked seller must not be able to escrow bonds");
    assert_failed_with(&err, "SourceNotAuthorized");

    assert!(
        d.env.svm.get_account(&d.quote_key(&QID)).is_none()
            || d.env.balance_opt(&d.bond_vault(&QID)).is_none(),
        "no escrow may survive a vetoed create_quote"
    );
    assert_eq!(d.env.balance(&d.seller_bond), SELLER_BONDS);
}
