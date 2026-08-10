//! Milestone 2 — transfer-hook happy paths.
//!
//! Every transfer here is a **real Token-2022 `TransferChecked`** against a mint
//! carrying the real Transfer Hook extension. Nothing is simulated: if these
//! pass, Token-2022 genuinely CPI'd into `eligibility_hook` and the hook
//! genuinely approved.
//!
//! These are the control tests. Every failure case in `adversarial/hook.rs` has
//! a counterpart here, because a "must fail" test that passes while the whole
//! mechanism is broken proves nothing — a lesson this project already learned
//! once in Milestone 1.

use solana_signer::Signer;
use veil_settlement::state::QuoteStatus;
use veil_tests::dvp::*;
use veil_tests::hook::*;

const QID: [u8; 32] = [77u8; 32];

/// The bond mint really does carry the extension, and the registry really is
/// wired to the settlement program. If this drifts, everything else is vacuous.
#[test]
fn fixture_actually_enables_the_transfer_hook() {
    use anchor_lang::solana_program::program_pack::Pack as _;
    let d = Dvp::new_hooked();

    let mint_account = d.env.svm.get_account(&d.bond_mint).expect("bond mint");
    assert!(
        mint_account.data.len() > spl_token_2022_interface::state::Mint::LEN,
        "bond mint has no extension data — the Transfer Hook extension is absent"
    );

    // The ELAM account must exist at the interface-mandated address.
    let elam = extra_account_meta_list_pda(&d.bond_mint);
    let elam_account = d.env.svm.get_account(&elam).expect("ELAM account missing");
    assert_eq!(elam_account.owner, eligibility_hook::ID);
    assert!(!elam_account.data.is_empty());

    // And the registry points at the settlement program.
    let registry = d.read_registry();
    assert_eq!(registry.mint, d.bond_mint);
    assert_eq!(registry.settlement_program, veil_settlement::ID);
    assert!(!registry.paused);
}

/// **The core security control.** An approved wallet transferring directly
/// through Token-2022 — no settlement program involved — succeeds.
///
/// Its adversarial twin is `unauthorized_direct_transfer_fails`. Together they
/// prove the hook is doing the deciding, rather than transfers failing for some
/// unrelated reason.
#[test]
fn authorized_direct_token_2022_transfer_succeeds() {
    let mut d = Dvp::new_hooked();

    let before_seller = d.env.balance(&d.seller_bond);
    let before_buyer = d.env.balance(&d.buyer_bond);

    let ix = direct_transfer_ix(
        &d.bond_mint,
        &d.seller_bond,
        &d.buyer_bond,
        &d.seller.pubkey(),
        (&d.seller.pubkey(), &d.buyer.pubkey()),
        5,
        BOND_DECIMALS,
    );

    let seller = d.seller.insecure_clone();
    d.env
        .send(&[ix], &seller, &[])
        .expect("an approved wallet must be able to transfer directly");

    assert_eq!(d.env.balance(&d.seller_bond), before_seller - 5);
    assert_eq!(d.env.balance(&d.buyer_bond), before_buyer + 5);
}

/// The full M1 lifecycle, unchanged, against a hook-enabled bond mint.
///
/// This is the "legitimate DvP still works" requirement: the hook fires three
/// times here — seller → escrow at creation, escrow → buyer at settlement — and
/// must approve every one of them.
#[test]
fn settlement_still_works_with_a_hook_enabled_bond() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID)
        .expect("create_quote must succeed for an approved seller");
    assert_eq!(d.snapshot(&QID).bond_vault, Some(QUOTE_BONDS));

    d.accept_quote(QID).expect("accept_quote");
    d.settle(QID)
        .expect("settlement must still succeed with the hook enabled");

    let settled = d.snapshot(&QID);
    assert_eq!(settled.buyer_bond, QUOTE_BONDS);
    assert_eq!(settled.seller_cash, QUOTE_CASH);
    assert_eq!(settled.seller_bond, SELLER_BONDS - QUOTE_BONDS);
    assert_eq!(settled.buyer_cash, BUYER_CASH - QUOTE_CASH);
    assert_eq!(settled.bond_vault, Some(0));
    assert_eq!(settled.cash_vault, Some(0));
    assert_eq!(d.read_quote(&QID).status, QuoteStatus::Settled);
}

/// Conservation still holds with the hook in the path.
#[test]
fn hooked_settlement_conserves_bonds() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).unwrap();
    d.accept_quote(QID).unwrap();
    d.settle(QID).unwrap();

    let after = d.snapshot(&QID);
    assert_eq!(
        after.seller_bond + after.buyer_bond + after.bond_vault.unwrap_or(0),
        SELLER_BONDS
    );
}

/// The refund path: escrow → seller. The seller is approved, the vault is
/// structurally recognised, so the hook permits it.
#[test]
fn cancel_refund_passes_the_hook() {
    let mut d = Dvp::new_hooked();

    d.create_quote(QID).unwrap();
    d.cancel(QID)
        .expect("refunding an approved seller must pass the hook");

    assert_eq!(d.snapshot(&QID).seller_bond, SELLER_BONDS);
    assert_eq!(d.snapshot(&QID).bond_vault, None);
}

/// A newly approved third party can receive bonds. Proves approval is what
/// grants access, not merely being one of the fixture's original actors.
#[test]
fn a_newly_approved_wallet_can_receive() {
    let mut d = Dvp::new_hooked();

    let newcomer = d.env.actor(100);
    let newcomer_bond = d
        .env
        .create_ata(&newcomer, &newcomer.pubkey(), &d.bond_mint);

    // Before approval it must fail...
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
    assert!(
        d.env.send(std::slice::from_ref(&ix), &seller, &[]).is_err(),
        "an unapproved newcomer must not be able to receive"
    );

    // ...and after approval it must succeed. Byte-identical instruction, same
    // accounts, same signer: the *only* thing that changed is the policy state.
    d.approve(&newcomer.pubkey(), eligibility_hook::constants::NO_EXPIRY)
        .expect("approve");

    // A byte-identical transaction has a byte-identical signature, which the
    // runtime rejects as a duplicate before it ever reaches the program.
    // Expiring the blockhash gives the retry a fresh signature without changing
    // anything the hook can see.
    d.env.svm.expire_blockhash();

    d.env
        .send(&[ix], &seller, &[])
        .expect("an approved newcomer must be able to receive");
    assert_eq!(d.env.balance(&newcomer_bond), 1);
}

/// An approval with a future expiry works until that moment arrives.
#[test]
fn approval_with_future_expiry_is_valid_before_it() {
    let mut d = Dvp::new_hooked();

    let newcomer = d.env.actor(100);
    let newcomer_bond = d
        .env
        .create_ata(&newcomer, &newcomer.pubkey(), &d.bond_mint);

    let expiry = d.env.now() + 3_600;
    d.approve(&newcomer.pubkey(), expiry).expect("approve");

    let ix = direct_transfer_ix(
        &d.bond_mint,
        &d.seller_bond,
        &newcomer_bond,
        &d.seller.pubkey(),
        (&d.seller.pubkey(), &newcomer.pubkey()),
        3,
        BOND_DECIMALS,
    );
    let seller = d.seller.insecure_clone();
    d.env
        .send(&[ix], &seller, &[])
        .expect("a non-expired approval must permit the transfer");
    assert_eq!(d.env.balance(&newcomer_bond), 3);
}
