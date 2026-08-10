//! Milestone 1 — the public delivery-versus-payment happy path.
//!
//! This is the test that proves the product claim. Everything else in the suite
//! exists to show the claim survives hostile input.

use solana_signer::Signer;
use veil_settlement::state::QuoteStatus;
use veil_tests::dvp::*;

const QID: [u8; 32] = [42u8; 32];

#[test]
fn full_dvp_lifecycle_settles_and_reconciles_exactly() {
    let mut d = Dvp::new();

    // ---- Opening positions ----------------------------------------------
    let opening = d.snapshot(&QID);
    assert_eq!(opening.seller_bond, SELLER_BONDS);
    assert_eq!(opening.buyer_cash, BUYER_CASH);
    assert_eq!(opening.buyer_bond, 0);
    assert_eq!(opening.seller_cash, 0);

    // ---- Seller publishes the quote, bonds go into escrow ----------------
    d.create_quote(QID).expect("create_quote should succeed");

    let after_create = d.snapshot(&QID);
    assert_eq!(after_create.seller_bond, SELLER_BONDS - QUOTE_BONDS);
    assert_eq!(after_create.bond_vault, Some(QUOTE_BONDS));
    assert_eq!(
        after_create.cash_vault, None,
        "the cash vault must not exist until the buyer accepts"
    );

    let quote = d.read_quote(&QID);
    assert_eq!(quote.status, QuoteStatus::Created);
    assert_eq!(quote.seller, d.seller.pubkey());
    assert_eq!(quote.buyer, d.buyer.pubkey());
    assert_eq!(quote.bond_amount, QUOTE_BONDS);
    assert_eq!(quote.cash_amount, QUOTE_CASH);
    assert_ne!(quote.terms_hash, [0u8; 32], "terms_hash must be populated");

    // ---- Buyer accepts, cash goes into escrow ----------------------------
    d.accept_quote(QID).expect("accept_quote should succeed");

    let after_accept = d.snapshot(&QID);
    assert_eq!(after_accept.buyer_cash, BUYER_CASH - QUOTE_CASH);
    assert_eq!(after_accept.cash_vault, Some(QUOTE_CASH));
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Accepted);

    // ---- Atomic settlement ----------------------------------------------
    d.settle(QID).expect("settle_public should succeed");

    let settled = d.snapshot(&QID);

    // The buyer has the bonds.
    assert_eq!(settled.buyer_bond, QUOTE_BONDS);
    // The seller has the cash.
    assert_eq!(settled.seller_cash, QUOTE_CASH);
    // The seller kept the bonds they did not sell.
    assert_eq!(settled.seller_bond, SELLER_BONDS - QUOTE_BONDS);
    // The buyer kept the cash they did not spend.
    assert_eq!(settled.buyer_cash, BUYER_CASH - QUOTE_CASH);
    // Both vaults are empty — nothing is stranded in escrow.
    assert_eq!(settled.bond_vault, Some(0));
    assert_eq!(settled.cash_vault, Some(0));

    // INV-06: the quote is terminal.
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Settled);

    let config = d.read_config();
    assert_eq!(config.quotes_created, 1);
    assert_eq!(config.quotes_settled, 1);
}

/// INV-02: settlement moves value, it never creates or destroys it.
///
/// Asserted across the whole system — both user accounts and both vaults — so
/// a leak into an escrow account would be caught, not just a leak into thin air.
#[test]
fn settlement_conserves_both_assets() {
    let mut d = Dvp::new();

    let before = d.snapshot(&QID);
    let bond_total_before = before.seller_bond
        + before.buyer_bond
        + before.bond_vault.unwrap_or(0)
        + before.cash_vault.map_or(0, |_| 0);
    let cash_total_before = before.seller_cash + before.buyer_cash + before.cash_vault.unwrap_or(0);

    d.create_quote(QID).unwrap();
    d.accept_quote(QID).unwrap();
    d.settle(QID).unwrap();

    let after = d.snapshot(&QID);
    let bond_total_after = after.seller_bond + after.buyer_bond + after.bond_vault.unwrap_or(0);
    let cash_total_after = after.seller_cash + after.buyer_cash + after.cash_vault.unwrap_or(0);

    assert_eq!(
        bond_total_before, bond_total_after,
        "bond units were created or destroyed"
    );
    assert_eq!(
        cash_total_before, cash_total_after,
        "cash units were created or destroyed"
    );
    assert_eq!(bond_total_after, SELLER_BONDS);
    assert_eq!(cash_total_after, BUYER_CASH);
}

/// A cancelled quote returns the bonds and leaves no program-owned account
/// behind (INV-14).
#[test]
fn cancel_refunds_the_seller_and_closes_the_vault() {
    let mut d = Dvp::new();

    d.create_quote(QID).unwrap();
    assert_eq!(d.snapshot(&QID).bond_vault, Some(QUOTE_BONDS));

    d.cancel(QID).expect("cancel_quote should succeed");

    let after = d.snapshot(&QID);
    assert_eq!(
        after.seller_bond, SELLER_BONDS,
        "the seller must get every bond back"
    );
    assert_eq!(
        after.bond_vault, None,
        "the vault must be closed, not merely emptied — INV-14"
    );
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Cancelled);
}
