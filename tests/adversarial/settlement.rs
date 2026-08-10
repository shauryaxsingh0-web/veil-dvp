//! Milestone 1 — attacks that must fail.
//!
//! A passing happy-path suite proves nothing about a settlement system. These
//! are the tests that make the security invariants meaningful: each one is a
//! concrete attempt to move value in a way the protocol forbids, plus an
//! assertion that **no balance changed** as a result.

use anchor_lang::solana_program::system_instruction;
use solana_signer::Signer;
use veil_settlement::state::QuoteStatus;
use veil_tests::dvp::*;

const QID: [u8; 32] = [42u8; 32];

/// Drive a scenario to the point where settlement is legal.
fn accepted() -> Dvp {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");
    d
}

// ===========================================================================
// INV-06 — a quote settles at most once
// ===========================================================================

#[test]
fn replaying_a_settled_quote_fails_and_moves_nothing() {
    let mut d = accepted();
    d.settle(QID).expect("first settlement should succeed");

    let after_first = d.snapshot(&QID);

    let replay = d.settle(QID);
    assert!(replay.is_err(), "a settled quote must not settle again");

    assert_eq!(
        d.snapshot(&QID),
        after_first,
        "the replay attempt changed balances"
    );
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Settled);
    assert_eq!(
        d.read_config().quotes_settled,
        1,
        "settlement counted twice"
    );
}

/// The nonce is part of the quote PDA seeds, so a duplicate is impossible at
/// the account level rather than by bookkeeping we could get wrong.
#[test]
fn duplicate_quote_id_fails() {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("first create_quote");

    let duplicate = d.create_quote(QID);
    assert!(
        duplicate.is_err(),
        "reusing a quote_id must fail — the PDA already exists"
    );
}

// ===========================================================================
// INV-07 — expired quotes never settle
// ===========================================================================

#[test]
fn expired_quote_cannot_settle() {
    let mut d = accepted();
    let expiry = d.read_quote(&QID).expiry;
    let before = d.snapshot(&QID);

    // Exactly at expiry: the boundary is exclusive, so this is already dead.
    d.env.warp_to(expiry);

    let result = d.settle(QID);
    assert!(result.is_err(), "an expired quote must not settle");

    assert_eq!(d.snapshot(&QID), before, "expired settlement moved value");
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Accepted);
}

#[test]
fn expired_quote_cannot_be_accepted() {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("create_quote");
    let expiry = d.read_quote(&QID).expiry;
    let before = d.snapshot(&QID);

    d.env.warp_to(expiry + 1);

    assert!(
        d.accept_quote(QID).is_err(),
        "an expired quote must not be accepted"
    );
    assert_eq!(d.snapshot(&QID), before);
}

// ===========================================================================
// INV-04 — only the bound parties may act
// ===========================================================================

#[test]
fn a_third_party_cannot_settle_someone_elses_quote() {
    let mut d = accepted();
    let before = d.snapshot(&QID);

    let attacker = d.env.actor(100);
    let ix = settle_public_ix(
        &attacker.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &d.cash_mint,
        &d.buyer_bond,
        &d.seller_cash,
        d.bond_extras(&d.quote_key(&QID), &d.buyer.pubkey()),
    );

    let result = d.env.send(&[ix], &attacker, &[]);
    assert!(result.is_err(), "a stranger must not be able to settle");
    assert_eq!(d.snapshot(&QID), before);
}

#[test]
fn a_third_party_cannot_accept_a_quote_bound_to_someone_else() {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("create_quote");
    let before = d.snapshot(&QID);

    let attacker = d.env.actor(100);
    let attacker_cash = d
        .env
        .create_ata(&attacker, &attacker.pubkey(), &d.cash_mint);
    let issuer = d.issuer.insecure_clone();
    d.env
        .mint_to(&issuer, &d.cash_mint, &issuer, &attacker_cash, BUYER_CASH);

    let ix = accept_quote_ix(
        &attacker.pubkey(),
        &d.quote_key(&QID),
        &d.cash_mint,
        &attacker_cash,
    );

    let result = d.env.send(&[ix], &attacker, &[]);
    assert!(
        result.is_err(),
        "only the buyer named in the quote may accept it"
    );
    assert_eq!(d.snapshot(&QID), before);
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Created);
}

#[test]
fn a_third_party_cannot_cancel_a_quote() {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("create_quote");
    let before = d.snapshot(&QID);

    let attacker = d.env.actor(100);
    let attacker_bond = d
        .env
        .create_ata(&attacker, &attacker.pubkey(), &d.bond_mint);

    let ix = cancel_quote_ix(
        &attacker.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &attacker_bond,
        d.bond_extras(&d.quote_key(&QID), &attacker.pubkey()),
    );

    assert!(
        d.env.send(&[ix], &attacker, &[]).is_err(),
        "only the seller may cancel their quote"
    );
    assert_eq!(d.snapshot(&QID), before);
}

/// Once the buyer has committed cash to escrow, the seller cannot unilaterally
/// walk away — otherwise acceptance would mean nothing.
#[test]
fn seller_cannot_cancel_after_acceptance() {
    let mut d = accepted();
    let before = d.snapshot(&QID);

    assert!(
        d.cancel(QID).is_err(),
        "an accepted quote must not be cancellable by the seller alone"
    );
    assert_eq!(d.snapshot(&QID), before);
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Accepted);
}

// ===========================================================================
// INV-09 — assets cannot be redirected
// ===========================================================================

#[test]
fn bonds_cannot_be_delivered_to_an_attacker_account() {
    let mut d = accepted();
    let before = d.snapshot(&QID);

    let attacker = d.env.actor(100);
    let attacker_bond = d
        .env
        .create_ata(&attacker, &attacker.pubkey(), &d.bond_mint);

    // The buyer signs correctly, but points delivery at an account they do not
    // own. The destination must be owned by `quote.buyer`.
    let ix = settle_public_ix(
        &d.buyer.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &d.cash_mint,
        &attacker_bond,
        &d.seller_cash,
        d.bond_extras(&d.quote_key(&QID), &attacker.pubkey()),
    );

    let buyer = d.buyer.insecure_clone();
    assert!(
        d.env.send(&[ix], &buyer, &[]).is_err(),
        "delivery to a non-buyer account must fail"
    );
    assert_eq!(d.snapshot(&QID), before);
    assert_eq!(d.env.balance(&attacker_bond), 0);
}

#[test]
fn payment_cannot_be_redirected_away_from_the_seller() {
    let mut d = accepted();
    let before = d.snapshot(&QID);

    let attacker = d.env.actor(100);
    let attacker_cash = d
        .env
        .create_ata(&attacker, &attacker.pubkey(), &d.cash_mint);

    let ix = settle_public_ix(
        &d.buyer.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &d.cash_mint,
        &d.buyer_bond,
        &attacker_cash,
        d.bond_extras(&d.quote_key(&QID), &d.buyer.pubkey()),
    );

    let buyer = d.buyer.insecure_clone();
    assert!(
        d.env.send(&[ix], &buyer, &[]).is_err(),
        "payment to a non-seller account must fail"
    );
    assert_eq!(d.snapshot(&QID), before);
    assert_eq!(d.env.balance(&attacker_cash), 0);
}

// ===========================================================================
// INV-08 — no substitution
// ===========================================================================

#[test]
fn a_substituted_mint_fails() {
    let mut d = accepted();
    let before = d.snapshot(&QID);

    // An attacker mints their own worthless asset and tries to settle against
    // it instead of the bond the quote actually names.
    let attacker = d.env.actor(100);
    let fake_bond = d.env.create_mint(&attacker, &attacker.pubkey(), 0);

    let ix = settle_public_ix(
        &d.buyer.pubkey(),
        &d.quote_key(&QID),
        &fake_bond,
        &d.cash_mint,
        &d.buyer_bond,
        &d.seller_cash,
        d.bond_extras(&d.quote_key(&QID), &d.buyer.pubkey()),
    );

    let buyer = d.buyer.insecure_clone();
    assert!(
        d.env.send(&[ix], &buyer, &[]).is_err(),
        "a mint that is not the quoted mint must be rejected"
    );
    assert_eq!(d.snapshot(&QID), before);
}

// ===========================================================================
// INV-01 / INV-13 — atomicity and rollback
// ===========================================================================

/// **The atomicity proof.**
///
/// A settlement that would succeed on its own is bundled into a transaction
/// with a second instruction that fails. Solana discards *every* account write
/// made by a failed transaction, so the completed settlement must vanish.
///
/// This is the honest way to demonstrate the property with this design. The
/// vaults are fully funded before `settle_public` runs and each leg's
/// preconditions are checked before any CPI, so a mid-instruction failure of
/// leg two is not reachable by supplying bad accounts — which is itself a good
/// thing. What an attacker *can* control is the rest of the transaction, and
/// that is exactly what this test exercises.
#[test]
fn a_failure_anywhere_in_the_transaction_discards_the_settlement() {
    let mut d = accepted();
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

    // A transfer the buyer cannot possibly afford. It fails, so the whole
    // transaction fails.
    let doomed = system_instruction::transfer(&d.buyer.pubkey(), &d.seller.pubkey(), u64::MAX);

    let buyer = d.buyer.insecure_clone();
    let result = d.env.send(&[settle, doomed], &buyer, &[]);
    assert!(result.is_err(), "the transaction must fail as a whole");

    // INV-13: not "reversed" — never committed.
    assert_eq!(
        d.snapshot(&QID),
        before,
        "a failed transaction left balance changes behind"
    );
    assert_eq!(
        d.read_quote(&QID).status,
        QuoteStatus::Accepted,
        "the quote status must be untouched by a failed transaction"
    );

    // And the settlement still works afterwards, on its own.
    d.settle(QID)
        .expect("settlement should succeed once the doomed instruction is gone");
    assert_eq!(d.snapshot(&QID).buyer_bond, QUOTE_BONDS);
    assert_eq!(d.snapshot(&QID).seller_cash, QUOTE_CASH);
}

/// Ordering must not matter: the settlement is equally discarded when the
/// failing instruction runs *first*.
#[test]
fn a_preceding_failure_also_discards_the_settlement() {
    let mut d = accepted();
    let before = d.snapshot(&QID);

    let doomed = system_instruction::transfer(&d.buyer.pubkey(), &d.seller.pubkey(), u64::MAX);
    let settle = settle_public_ix(
        &d.buyer.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &d.cash_mint,
        &d.buyer_bond,
        &d.seller_cash,
        d.bond_extras(&d.quote_key(&QID), &d.buyer.pubkey()),
    );

    let buyer = d.buyer.insecure_clone();
    assert!(d.env.send(&[doomed, settle], &buyer, &[]).is_err());

    assert_eq!(d.snapshot(&QID), before);
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Accepted);
}

// ===========================================================================
// Lifecycle guards
// ===========================================================================

#[test]
fn an_unaccepted_quote_cannot_settle() {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("create_quote");
    let before = d.snapshot(&QID);

    assert!(
        d.settle(QID).is_err(),
        "settling before acceptance would hand over bonds with no payment escrowed"
    );
    assert_eq!(d.snapshot(&QID), before);
}

#[test]
fn a_cancelled_quote_cannot_be_accepted_or_settled() {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("create_quote");
    d.cancel(QID).expect("cancel_quote");

    let before = d.snapshot(&QID);
    assert!(
        d.accept_quote(QID).is_err(),
        "cancelled quotes are terminal"
    );
    assert!(d.settle(QID).is_err(), "cancelled quotes are terminal");
    assert_eq!(d.snapshot(&QID), before);
}

#[test]
fn a_quote_cannot_be_accepted_twice() {
    let mut d = accepted();
    let before = d.snapshot(&QID);

    assert!(
        d.accept_quote(QID).is_err(),
        "double acceptance would escrow the buyer's cash twice"
    );
    assert_eq!(d.snapshot(&QID), before);
}
