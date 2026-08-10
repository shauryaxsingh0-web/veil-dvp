//! Quote lifecycle: every state has a safe terminal path for escrowed assets.
//!
//! The claim these tests defend is stronger than "the happy path works". It is:
//! **no reachable state strands assets or leaves a quote unclosable**, including
//! when the compliance policy refuses a refund.

use solana_signer::Signer;
use veil_settlement::state::QuoteStatus;
use veil_tests::dvp::*;

const QID: [u8; 32] = [9u8; 32];

// ===========================================================================
// Created → Cancelled → closed
// ===========================================================================

#[test]
fn cancelled_quote_fully_unwinds_and_closes() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).expect("create_quote");
    d.cancel(QID).expect("cancel_quote");

    // cancel_quote already refunded and closed the bond vault.
    assert_eq!(d.snapshot(&QID).seller_bond, SELLER_BONDS);
    assert_eq!(d.snapshot(&QID).bond_vault, None);

    d.close(QID).expect("close_quote");
    assert!(!d.quote_exists(QID), "the quote account must be gone");
}

// ===========================================================================
// Created → Expired → reclaimed → closed
// ===========================================================================

#[test]
fn expired_unaccepted_quote_unwinds_and_closes() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).expect("create_quote");
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);

    d.expire(QID).expect("expire_quote");
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Expired);
    // Expiry moves nothing.
    assert_eq!(d.snapshot(&QID).bond_vault, Some(QUOTE_BONDS));

    d.reclaim_bond(QID).expect("seller reclaims the bond vault");
    assert_eq!(d.snapshot(&QID).seller_bond, SELLER_BONDS);
    assert_eq!(d.snapshot(&QID).bond_vault, None, "vault must be closed");

    d.close(QID).expect("close_quote");
    assert!(!d.quote_exists(QID));
}

// ===========================================================================
// Accepted → Expired → both legs reclaimed → closed
// ===========================================================================

#[test]
fn expired_accepted_quote_returns_both_legs_and_closes() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");

    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire_quote");

    d.reclaim_bond(QID).expect("seller reclaims bonds");
    d.reclaim_cash(QID).expect("buyer reclaims cash");

    let after = d.snapshot(&QID);
    assert_eq!(after.seller_bond, SELLER_BONDS, "seller whole again");
    assert_eq!(after.buyer_cash, BUYER_CASH, "buyer whole again");
    assert_eq!(after.bond_vault, None);
    assert_eq!(after.cash_vault, None);

    d.close(QID).expect("close_quote");
    assert!(!d.quote_exists(QID));
}

// ===========================================================================
// Settled → empty vaults closed → closed (rent recovery, INV-14)
// ===========================================================================

#[test]
fn settled_quote_recovers_all_rent() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");
    d.settle(QID).expect("settle");

    // Both vaults exist at zero balance after settlement.
    assert_eq!(d.snapshot(&QID).bond_vault, Some(0));
    assert_eq!(d.snapshot(&QID).cash_vault, Some(0));

    let seller_lamports_before = d.env.svm.get_account(&d.seller.pubkey()).unwrap().lamports;

    d.reclaim_bond(QID).expect("close the empty bond vault");
    d.reclaim_cash(QID).expect("close the empty cash vault");
    assert_eq!(d.snapshot(&QID).bond_vault, None);
    assert_eq!(d.snapshot(&QID).cash_vault, None);

    d.close(QID).expect("close_quote");
    assert!(!d.quote_exists(QID));

    let seller_lamports_after = d.env.svm.get_account(&d.seller.pubkey()).unwrap().lamports;
    assert!(
        seller_lamports_after > seller_lamports_before,
        "the seller must recover rent, got {seller_lamports_before} -> {seller_lamports_after}"
    );

    // Balances from the settlement itself are untouched by the cleanup.
    assert_eq!(d.snapshot(&QID).buyer_bond, QUOTE_BONDS);
    assert_eq!(d.snapshot(&QID).seller_cash, QUOTE_CASH);
}

// ===========================================================================
// THE COMPLIANCE DEADLOCK — revoked seller
// ===========================================================================

/// The edge case this milestone exists to close.
///
/// A seller escrows bonds, is then revoked, and can no longer receive their own
/// refund — the hook correctly refuses it. Without a quarantine path the bonds
/// and the quote's rent are stranded permanently.
///
/// The full route, and what each step proves:
#[test]
fn revoked_seller_deadlock_is_resolved_by_quarantine() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).expect("create_quote");
    d.revoke(&d.seller.pubkey().clone()).expect("revoke seller");

    // 1. The refund really is blocked — this is a genuine deadlock, not a
    //    hypothetical one.
    assert!(
        d.cancel(QID).is_err(),
        "control: a revoked seller cannot be refunded"
    );

    // 2. The quote can still reach a terminal state. Liveness of the state
    //    machine does not depend on the compliance policy.
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID)
        .expect("expiry must succeed regardless of compliance");
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Expired);

    // 3. Reclaim is still blocked, because the assets still cannot lawfully
    //    reach the seller.
    assert!(
        d.reclaim_bond(QID).is_err(),
        "a revoked seller still cannot receive the bonds"
    );

    // 4. Quarantine relocates them and frees the quote.
    d.quarantine_bond(QID)
        .expect("admin quarantines the escrow");
    assert_eq!(d.snapshot(&QID).bond_vault, None, "quote vault closed");
    assert_eq!(
        d.quarantined_balance(&d.bond_mint, &d.seller.pubkey()),
        Some(QUOTE_BONDS),
        "bonds are now in the seller's quarantine"
    );
    let q = d
        .read_quarantine(&d.bond_mint, &d.seller.pubkey())
        .expect("quarantine record");
    assert_eq!(q.beneficiary, d.seller.pubkey());
    assert_eq!(q.total_quarantined, QUOTE_BONDS);

    // 5. The quote closes and its rent comes back.
    d.close(QID).expect("close_quote");
    assert!(!d.quote_exists(QID));

    // 6. The seller still cannot get the bonds — compliance is intact.
    assert!(
        d.release_bond_quarantine().is_err(),
        "quarantine must not hand a restricted asset to a revoked holder"
    );

    // 7. Re-approval, and only then, releases them.
    d.approve(
        &d.seller.pubkey().clone(),
        eligibility_hook::constants::NO_EXPIRY,
    )
    .expect("re-approve seller");
    d.release_bond_quarantine()
        .expect("an approved beneficiary must be able to release");

    assert_eq!(d.env.balance(&d.seller_bond), SELLER_BONDS);
    assert_eq!(
        d.quarantined_balance(&d.bond_mint, &d.seller.pubkey()),
        None
    );
    assert!(
        d.read_quarantine(&d.bond_mint, &d.seller.pubkey())
            .is_none(),
        "the quarantine record must be closed once drained"
    );
}

/// Expiry is permissionless: a stranger can push a dead quote terminal.
#[test]
fn anyone_can_expire_a_dead_quote() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");

    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);

    let stranger = d.env.actor(10);
    let ix = expire_quote_ix(&stranger.pubkey(), &d.quote_key(&QID));
    d.env
        .send(&[ix], &stranger, &[])
        .expect("expiry must be permissionless");

    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Expired);
}
