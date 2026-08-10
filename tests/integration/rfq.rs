//! Milestone 3 — offchain seller-signed RFQ, happy paths.
use veil_settlement::state::QuoteStatus;
use veil_tests::dvp::*;

const QID: [u8; 32] = [31u8; 32];

/// The control for every adversarial RFQ test.
#[test]
fn a_correctly_signed_rfq_creates_the_quote() {
    let mut d = Dvp::new_hooked();
    d.create_quote_signed(QID)
        .expect("a canonical Ed25519-signed RFQ must be accepted");

    let q = d.read_quote(&QID);
    assert_eq!(q.status, QuoteStatus::Created);
    assert_eq!(q.bond_amount, QUOTE_BONDS);
    assert_eq!(q.cash_amount, QUOTE_CASH);
    assert_eq!(d.snapshot(&QID).bond_vault, Some(QUOTE_BONDS));
}

/// A signed quote settles exactly like a manually created one.
#[test]
fn a_signed_quote_settles_normally() {
    let mut d = Dvp::new_hooked();
    d.create_quote_signed(QID).expect("signed create");
    d.accept_quote(QID).expect("accept");
    d.settle(QID).expect("settle");

    let s = d.snapshot(&QID);
    assert_eq!(s.buyer_bond, QUOTE_BONDS);
    assert_eq!(s.seller_cash, QUOTE_CASH);
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Settled);
}
