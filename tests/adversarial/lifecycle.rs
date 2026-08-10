//! Lifecycle and quarantine attacks that must fail.
//!
//! The quarantine path hands an administrator a new instruction that touches
//! escrowed assets. That is exactly the kind of "rescue" mechanism that turns
//! into a theft backdoor, so most of this file is about proving it is not one.

use solana_signer::Signer;
use veil_settlement::state::QuoteStatus;
use veil_tests::assert_failed_with;
use veil_tests::dvp::*;

const QID: [u8; 32] = [9u8; 32];

/// A quote driven to Expired with the bond still escrowed and the seller revoked.
fn deadlocked() -> Dvp {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.revoke(&d.seller.pubkey().clone()).expect("revoke");
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire");
    d
}

// ===========================================================================
// expire_quote
// ===========================================================================

#[test]
fn a_live_quote_cannot_be_expired_early() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");

    let err = d
        .expire(QID)
        .expect_err("expiry before the deadline must fail");
    assert_failed_with(&err, "QuoteNotExpired");
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Created);
}

#[test]
fn a_settled_quote_cannot_be_relabelled_expired() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept");
    d.settle(QID).expect("settle");

    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);

    let err = d.expire(QID).expect_err("a settled quote is final");
    assert_failed_with(&err, "InvalidQuoteStatus");
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Settled);
}

#[test]
fn expiry_is_not_repeatable() {
    let mut d = deadlocked();
    let err = d.expire(QID).expect_err("double expiry must fail");
    assert_failed_with(&err, "InvalidQuoteStatus");
}

// ===========================================================================
// reclaim_escrow
// ===========================================================================

#[test]
fn escrow_cannot_be_reclaimed_from_a_live_quote() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    let before = d.snapshot(&QID);

    let err = d
        .reclaim_bond(QID)
        .expect_err("a live quote's escrow is the counterparty's assurance");
    assert_failed_with(&err, "QuoteNotTerminal");
    assert_eq!(d.snapshot(&QID), before);
}

/// INV-04: you may only reclaim the leg you funded.
#[test]
fn the_buyer_cannot_reclaim_the_sellers_bond_vault() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept");
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire");

    let before = d.snapshot(&QID);
    let quote = d.quote_key(&QID);

    let ix = reclaim_escrow_ix(
        &d.buyer.pubkey(),
        &quote,
        &d.bond_mint,
        &d.buyer_bond,
        d.bond_extras(&quote, &d.buyer.pubkey()),
    );
    let buyer = d.buyer.insecure_clone();
    let err = d
        .env
        .send(&[ix], &buyer, &[])
        .expect_err("the buyer did not fund the bond vault");
    assert_failed_with(&err, "NotVaultFunder");
    assert_eq!(d.snapshot(&QID), before);

    // Control: the buyer *can* reclaim the leg they did fund.
    d.reclaim_cash(QID).expect("buyer reclaims their own cash");
}

#[test]
fn reclaim_cannot_be_redirected_to_a_foreign_account() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire");

    let attacker = d.env.actor(50);
    let attacker_bond = d
        .env
        .create_ata(&attacker, &attacker.pubkey(), &d.bond_mint);
    let before = d.snapshot(&QID);
    let quote = d.quote_key(&QID);

    let ix = reclaim_escrow_ix(
        &d.seller.pubkey(),
        &quote,
        &d.bond_mint,
        &attacker_bond,
        d.bond_extras(&quote, &attacker.pubkey()),
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("payout must land in an account the claimant owns");
    assert_failed_with(&err, "TokenAccountOwnerMismatch");
    assert_eq!(d.snapshot(&QID), before);
    assert_eq!(d.env.balance(&attacker_bond), 0);
}

// ===========================================================================
// close_quote
// ===========================================================================

/// The ordering property that keeps vaults spendable: closing the quote would
/// destroy the PDA that is the vaults' authority.
#[test]
fn a_quote_with_an_open_vault_cannot_be_closed() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire");

    let err = d
        .close(QID)
        .expect_err("closing the quote would strand the vault forever");
    assert_failed_with(&err, "VaultStillOpen");
    assert!(d.quote_exists(QID));

    // Control: once the vault is gone, closing works.
    d.reclaim_bond(QID).expect("reclaim");
    d.close(QID).expect("close after reclaim");
    assert!(!d.quote_exists(QID));
}

#[test]
fn a_live_quote_cannot_be_closed() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");

    let err = d.close(QID).expect_err("a live quote is not closable");
    assert_failed_with(&err, "QuoteNotTerminal");
    assert!(d.quote_exists(QID));
}

#[test]
fn only_the_seller_can_close_a_quote() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.cancel(QID).expect("cancel");

    let attacker = d.env.actor(50);
    let ix = close_quote_ix(
        &attacker.pubkey(),
        &d.quote_key(&QID),
        &d.bond_mint,
        &d.cash_mint,
    );
    let err = d
        .env
        .send(&[ix], &attacker, &[])
        .expect_err("only the seller, who paid the rent, may close");
    assert_failed_with(&err, "NotSeller");
    assert!(d.quote_exists(QID));

    // Control.
    d.close(QID).expect("the seller can close");
}

// ===========================================================================
// quarantine_escrow — the administrator must gain nothing
// ===========================================================================

#[test]
fn a_non_admin_cannot_quarantine() {
    let mut d = deadlocked();
    let before = d.snapshot(&QID);

    let attacker = d.env.actor(50);
    let quote = d.quote_key(&QID);
    let beneficiary = d.seller.pubkey();
    let q = quarantine_pda(&d.bond_mint, &beneficiary);
    let ix = quarantine_escrow_ix(
        &attacker.pubkey(),
        &quote,
        &d.bond_mint,
        &beneficiary,
        d.bond_extras(&quote, &q),
    );
    let err = d
        .env
        .send(&[ix], &attacker, &[])
        .expect_err("quarantine is admin-only");
    assert_failed_with(&err, "NotAdmin");
    assert_eq!(d.snapshot(&QID), before);
}

/// **The theft test.** The administrator names themselves as beneficiary.
///
/// The quarantine address is derived from `beneficiary`, so a different value
/// produces a different, admin-controlled destination. The handler recomputes
/// who funded the vault and refuses anything else.
#[test]
fn the_admin_cannot_name_themselves_beneficiary() {
    let mut d = deadlocked();
    let before = d.snapshot(&QID);

    let admin_key = d.admin.pubkey();
    let quote = d.quote_key(&QID);
    let q = quarantine_pda(&d.bond_mint, &admin_key);
    let ix = quarantine_escrow_ix(
        &admin_key,
        &quote,
        &d.bond_mint,
        &admin_key, // the lie
        d.bond_extras(&quote, &q),
    );
    let admin = d.admin.insecure_clone();
    let err = d
        .env
        .send(&[ix], &admin, &[])
        .expect_err("the admin must not be able to redirect the beneficiary");
    assert_failed_with(&err, "WrongBeneficiary");

    assert_eq!(d.snapshot(&QID), before, "nothing moved");
    assert_eq!(d.quarantined_balance(&d.bond_mint, &admin_key), None);
}

/// An arbitrary third party cannot be named either.
#[test]
fn the_admin_cannot_name_an_arbitrary_beneficiary() {
    let mut d = deadlocked();
    let outsider = d.env.actor(10).pubkey();
    let quote = d.quote_key(&QID);
    let q = quarantine_pda(&d.bond_mint, &outsider);

    let ix = quarantine_escrow_ix(
        &d.admin.pubkey(),
        &quote,
        &d.bond_mint,
        &outsider,
        d.bond_extras(&quote, &q),
    );
    let admin = d.admin.insecure_clone();
    let err = d
        .env
        .send(&[ix], &admin, &[])
        .expect_err("the beneficiary is a fact about the quote, not a choice");
    assert_failed_with(&err, "WrongBeneficiary");
    assert_eq!(d.quarantined_balance(&d.bond_mint, &outsider), None);
}

#[test]
fn a_live_quote_cannot_be_quarantined() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    let before = d.snapshot(&QID);

    let err = d
        .quarantine_bond(QID)
        .expect_err("an in-flight trade must be untouchable by the admin");
    assert_failed_with(&err, "QuoteNotTerminal");
    assert_eq!(d.snapshot(&QID), before);
}

/// Quarantining twice must not double-count or re-open anything: the first
/// call closed the vault, so the second has nothing to take.
#[test]
fn quarantine_is_not_repeatable() {
    let mut d = deadlocked();
    d.quarantine_bond(QID).expect("first quarantine");

    let held = d.quarantined_balance(&d.bond_mint, &d.seller.pubkey());
    assert_eq!(held, Some(QUOTE_BONDS));

    d.env.svm.expire_blockhash();
    assert!(
        d.quarantine_bond(QID).is_err(),
        "a second quarantine must fail — the vault is already gone"
    );
    assert_eq!(
        d.quarantined_balance(&d.bond_mint, &d.seller.pubkey()),
        held,
        "quarantined balance must not change"
    );
}

// ===========================================================================
// release_quarantine
// ===========================================================================

#[test]
fn only_the_beneficiary_can_release_quarantine() {
    let mut d = deadlocked();
    d.quarantine_bond(QID).expect("quarantine");
    d.approve(
        &d.seller.pubkey().clone(),
        eligibility_hook::constants::NO_EXPIRY,
    )
    .expect("re-approve seller");

    // Even the administrator who created the quarantine cannot withdraw.
    let admin = d.admin.insecure_clone();
    let admin_bond = d.env.create_ata(&admin, &admin.pubkey(), &d.bond_mint);
    let beneficiary = d.seller.pubkey();
    let q = quarantine_pda(&d.bond_mint, &beneficiary);

    let ix = release_quarantine_ix(
        &admin.pubkey(),
        &d.bond_mint,
        &admin_bond,
        d.bond_extras(&q, &admin.pubkey()),
    );
    assert!(
        d.env.send(&[ix], &admin, &[]).is_err(),
        "the administrator has no path to quarantined assets"
    );
    assert_eq!(
        d.quarantined_balance(&d.bond_mint, &beneficiary),
        Some(QUOTE_BONDS)
    );
    assert_eq!(d.env.balance(&admin_bond), 0);

    // Control: the beneficiary can.
    d.release_bond_quarantine().expect("beneficiary releases");
}

#[test]
fn quarantine_release_cannot_be_redirected() {
    let mut d = deadlocked();
    d.quarantine_bond(QID).expect("quarantine");
    d.approve(
        &d.seller.pubkey().clone(),
        eligibility_hook::constants::NO_EXPIRY,
    )
    .expect("re-approve");

    let attacker = d.env.actor(50);
    let attacker_bond = d
        .env
        .create_ata(&attacker, &attacker.pubkey(), &d.bond_mint);
    let beneficiary = d.seller.pubkey();
    let q = quarantine_pda(&d.bond_mint, &beneficiary);

    let ix = release_quarantine_ix(
        &beneficiary,
        &d.bond_mint,
        &attacker_bond,
        d.bond_extras(&q, &attacker.pubkey()),
    );
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("release must land in an account the beneficiary owns");
    assert_failed_with(&err, "TokenAccountOwnerMismatch");
    assert_eq!(d.env.balance(&attacker_bond), 0);
    assert_eq!(
        d.quarantined_balance(&d.bond_mint, &beneficiary),
        Some(QUOTE_BONDS)
    );
}

/// **Rollback.** A release refused by the hook must leave the quarantine
/// completely intact — including the `close = beneficiary` on the record, which
/// Anchor would otherwise have applied.
#[test]
fn a_refused_release_leaves_the_quarantine_intact() {
    let mut d = deadlocked();
    d.quarantine_bond(QID).expect("quarantine");

    let beneficiary = d.seller.pubkey();
    let before_record = d
        .read_quarantine(&d.bond_mint, &beneficiary)
        .expect("record exists");
    let before_balance = d.quarantined_balance(&d.bond_mint, &beneficiary);

    // Seller is still revoked.
    let err = d
        .release_bond_quarantine()
        .expect_err("a revoked beneficiary must not receive");
    assert_failed_with(&err, "DestinationNotAuthorized");

    let after_record = d
        .read_quarantine(&d.bond_mint, &beneficiary)
        .expect("record must survive the failed release");
    assert_eq!(after_record.beneficiary, before_record.beneficiary);
    assert_eq!(
        after_record.total_quarantined,
        before_record.total_quarantined
    );
    assert_eq!(
        d.quarantined_balance(&d.bond_mint, &beneficiary),
        before_balance
    );
    assert_eq!(d.env.balance(&d.seller_bond), SELLER_BONDS - QUOTE_BONDS);

    // Control: approval makes the identical call succeed.
    d.approve(&beneficiary, eligibility_hook::constants::NO_EXPIRY)
        .expect("approve");
    d.env.svm.expire_blockhash();
    d.release_bond_quarantine().expect("now it works");
    assert_eq!(d.env.balance(&d.seller_bond), SELLER_BONDS);
}

#[test]
fn quarantine_cannot_be_released_twice() {
    let mut d = deadlocked();
    d.quarantine_bond(QID).expect("quarantine");
    d.approve(
        &d.seller.pubkey().clone(),
        eligibility_hook::constants::NO_EXPIRY,
    )
    .expect("approve");

    d.release_bond_quarantine().expect("first release");
    assert_eq!(d.env.balance(&d.seller_bond), SELLER_BONDS);

    d.env.svm.expire_blockhash();
    assert!(
        d.release_bond_quarantine().is_err(),
        "a drained quarantine must not pay out again"
    );
    assert_eq!(
        d.env.balance(&d.seller_bond),
        SELLER_BONDS,
        "no double payout"
    );
}
