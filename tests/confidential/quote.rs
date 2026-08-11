//! `create_quote_confidential` — the creation half of the confidential path.
//!
//! This entrypoint had no test at all when it was written, and it showed: it
//! created the bond vault and never funded it. A confidential quote would have
//! reached `settle_confidential` with an empty delivery leg and failed
//! `VaultUnderfunded` at the last possible moment — after the buyer had funded
//! the cash side and paid rent for four proof contexts.
//!
//! The rule these tests hold the code to is that **a confidential quote differs
//! from a public one in exactly one respect**: the cash amount is replaced by a
//! commitment. Everything about the bond leg — escrow, the eligibility hook,
//! cancellation, the terms hash, the config counter — is identical, because the
//! bond leg is entirely public (`docs/PRIVACY_MODEL.md` §5).
//!
//! Nothing here interprets the commitment. Its cryptographic meaning is tested
//! against a real validator, because LiteSVM has no ZK ElGamal proof program.

use solana_signer::Signer;
use veil_settlement::state::{QuoteStatus, SettlementMode};
use veil_tests::{
    assert_failed_with,
    dvp::{Dvp, DEFAULT_TTL, DEMO_CASH_COMMITMENT, QUOTE_BONDS, SELLER_BONDS},
};

const QID: [u8; 32] = [0xC1u8; 32];

/// The regression for the omission described above: the seller actually parts
/// with the bonds.
#[test]
fn confidential_quote_escrows_the_bond() {
    let mut d = Dvp::new();
    d.create_quote_confidential(QID).expect("create failed");

    assert_eq!(
        d.env.balance(&d.bond_vault(&QID)),
        QUOTE_BONDS,
        "the bond vault must hold the quoted quantity"
    );
    assert_eq!(
        d.env.balance(&d.seller_bond),
        SELLER_BONDS - QUOTE_BONDS,
        "the seller's own account must be debited by the same amount"
    );
}

/// The escrow is the same escrow the public path builds, so it unwinds the same
/// way. This is what makes the vault a real custody arrangement rather than a
/// balance the program wrote down.
#[test]
fn the_escrowed_bond_can_be_cancelled_back_to_the_seller() {
    let mut d = Dvp::new();
    d.create_quote_confidential(QID).expect("create failed");
    d.cancel(QID).expect("cancel failed");

    assert_eq!(d.env.balance(&d.seller_bond), SELLER_BONDS);
    assert_eq!(
        d.env.balance_opt(&d.bond_vault(&QID)),
        None,
        "a cancelled quote's vault is closed, not merely emptied (INV-14)"
    );
}

/// The protocol counter must not silently under-count confidential trades.
#[test]
fn confidential_quote_is_counted() {
    let mut d = Dvp::new();
    let before = d.read_config().quotes_created;
    d.create_quote_confidential(QID).expect("create failed");
    assert_eq!(d.read_config().quotes_created, before + 1);
}

/// The whole point: no plaintext amount is written anywhere on the account.
#[test]
fn confidential_quote_stores_a_commitment_and_no_plaintext_amount() {
    let mut d = Dvp::new();
    d.create_quote_confidential(QID).expect("create failed");

    let q = d.read_quote(&QID);
    assert_eq!(q.settlement_mode, SettlementMode::ConfidentialCash);
    assert_eq!(q.status, QuoteStatus::Created);
    assert_eq!(q.cash_commitment, DEMO_CASH_COMMITMENT);
    assert_eq!(
        q.cash_amount, 0,
        "a confidential quote must carry no plaintext cash amount"
    );
    assert_eq!(q.bond_amount, QUOTE_BONDS, "the bond amount is public");
}

/// INV-03: the commitment is inside the signed terms, so it cannot be swapped
/// after the fact. Recomputed here from the program's own hash function against
/// the values the test chose, not against the values the account reports.
#[test]
fn the_commitment_is_bound_into_the_terms_hash() {
    let mut d = Dvp::new();
    let expiry = d.env.now() + DEFAULT_TTL;
    d.create_quote_confidential_with(
        QID,
        d.buyer.pubkey(),
        QUOTE_BONDS,
        DEMO_CASH_COMMITMENT,
        expiry,
    )
    .expect("create failed");

    let q = d.read_quote(&QID);
    assert_eq!(
        q.terms_hash,
        d.confidential_terms_hash(&QID, expiry, &DEMO_CASH_COMMITMENT),
        "stored terms hash must equal an independently recomputed one"
    );

    // And a different commitment is a different quote. Without this the
    // commitment would be decoration.
    let mut other = DEMO_CASH_COMMITMENT;
    other[0] ^= 0xFF;
    assert_ne!(
        q.terms_hash,
        d.confidential_terms_hash(&QID, expiry, &other),
        "changing the commitment must change the terms hash"
    );
}

/// A "confidential" quote that commits to nothing binds nothing.
#[test]
fn a_zero_commitment_is_rejected() {
    let mut d = Dvp::new();
    let expiry = d.env.now() + DEFAULT_TTL;
    let err = d
        .create_quote_confidential_with(QID, d.buyer.pubkey(), QUOTE_BONDS, [0u8; 64], expiry)
        .expect_err("a zero commitment must be rejected");
    assert_failed_with(&err, "MissingCashCommitment");
    assert!(!d.quote_exists(QID), "no quote may survive the rejection");
}

/// INV-16: the confidential path is not a way around the compliance policy.
/// The escrow CPI runs the hook, so an unapproved seller cannot publish a
/// confidential quote — which also proves the transfer genuinely happens rather
/// than being skipped.
#[test]
fn the_bond_escrow_runs_the_eligibility_hook() {
    let mut d = Dvp::new_hooked();
    // A tenth of the inventory each time, so the second attempt fails on the
    // policy rather than on the seller having already escrowed everything.
    const LOT: u64 = SELLER_BONDS / 10;
    let expiry = d.env.now() + DEFAULT_TTL;
    let buyer = d.buyer.pubkey();

    d.create_quote_confidential_with(QID, buyer, LOT, DEMO_CASH_COMMITMENT, expiry)
        .expect("an approved seller must succeed");

    let seller = d.seller.pubkey();
    d.revoke(&seller).expect("revoke failed");

    let second: [u8; 32] = [0xC2u8; 32];
    let err = d
        .create_quote_confidential_with(second, buyer, LOT, DEMO_CASH_COMMITMENT, expiry)
        .expect_err("a revoked seller must be refused");
    // The hook names the *side* that failed, not merely that someone did: the
    // seller is the source of the escrow transfer.
    assert_failed_with(&err, "SourceNotAuthorized");
    assert!(!d.quote_exists(second));
    assert_eq!(
        d.env.balance(&d.seller_bond),
        SELLER_BONDS - LOT,
        "the refused quote must move nothing"
    );
}

/// A seller who does not hold the bonds cannot create the quote, and the whole
/// instruction rolls back — no orphaned quote account is left behind (INV-13).
#[test]
fn a_seller_without_the_bonds_creates_nothing() {
    let mut d = Dvp::new();
    let expiry = d.env.now() + DEFAULT_TTL;
    d.create_quote_confidential_with(
        QID,
        d.buyer.pubkey(),
        SELLER_BONDS + 1,
        DEMO_CASH_COMMITMENT,
        expiry,
    )
    .expect_err("escrowing more than the seller holds must fail");

    assert!(!d.quote_exists(QID));
    assert_eq!(d.env.balance(&d.seller_bond), SELLER_BONDS);
    assert_eq!(d.env.balance_opt(&d.bond_vault(&QID)), None);
}

/// The two settlement paths are not interchangeable. A confidential quote must
/// not be settleable by the public path, which would move a `cash_amount` of
/// zero and hand the bond over for free.
#[test]
fn a_confidential_quote_cannot_settle_on_the_public_path() {
    let mut d = Dvp::new();
    d.create_quote_confidential(QID).expect("create failed");
    d.accept_quote(QID).expect("accept failed");

    let before = d.snapshot(&QID);
    let err = d
        .settle(QID)
        .expect_err("settle_public must refuse a confidential quote");
    assert_failed_with(&err, "WrongSettlementMode");
    assert_eq!(d.snapshot(&QID), before, "nothing may move");
}
