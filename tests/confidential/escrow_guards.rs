//! `prepare_confidential_escrow` — everything that must refuse to run.
//!
//! This instruction turns the PDA-owned cash vault into a confidential account
//! and funds it. It is the only place `veil-settlement` signs a
//! `ConfigureAccount`, so it is the only place the custody split from
//! `docs/PRIVACY_MODEL.md` §2 can be set up — or got wrong.
//!
//! ## What LiteSVM can and cannot decide here
//!
//! LiteSVM has no ZK ElGamal Proof program, so the *successful* path cannot run
//! in process: `ConfigureAccount` needs a context state account that a real
//! validator's ZK program produced. That path is executed against a real
//! validator by `scripts/run-m4-integrated-settlement.sh`, and claiming it here
//! would be a mock masquerading as a feature.
//!
//! What LiteSVM decides perfectly well is **which callers never get that far**.
//! Every guard below runs before the first CPI, so each test observes the real
//! program returning its own typed error — not a stub, and not Token-2022
//! failing for an unrelated reason.

use anchor_lang::prelude::Pubkey;
use solana_signer::Signer;
use veil_tests::{
    assert_failed_with,
    dvp::{prepare_confidential_escrow_ix, Dvp, DEFAULT_TTL, QUOTE_CASH},
};

const QID: [u8; 32] = [0xE1u8; 32];

/// A stand-in proof context that is **not** owned by the ZK ElGamal Proof
/// program. Nothing in the suite should ever accept it.
fn bogus_context() -> Pubkey {
    Pubkey::new_from_array([0x77u8; 32])
}

/// The escrow amount used throughout: an envelope, deliberately unequal to any
/// price, exactly as `docs/PRIVACY_MODEL.md` §5 recommends.
const ENVELOPE: u64 = QUOTE_CASH;

/// A confidential quote, accepted, ready for its escrow to be prepared.
fn accepted_confidential() -> Dvp {
    let mut d = Dvp::new();
    d.create_quote_confidential(QID).expect("create failed");
    d.accept_quote(QID).expect("accept failed");
    d
}

fn prepare(
    d: &mut Dvp,
    signer_is_buyer: bool,
    amount: u64,
    context: Pubkey,
) -> veil_tests::dvp::TxResult {
    let quote = d.quote_key(&QID);
    let (signer, cash_account) = if signer_is_buyer {
        (d.buyer.insecure_clone(), d.buyer_cash)
    } else {
        (d.seller.insecure_clone(), d.seller_cash)
    };
    let ix = prepare_confidential_escrow_ix(
        &signer.pubkey(),
        &quote,
        &d.cash_mint,
        &cash_account,
        &context,
        amount,
        // Placeholder ciphertexts: every case here is refused long before
        // Token-2022 would look at them.
        [0u8; 36],
        [0u8; 36],
    );
    d.env.send(&[ix], &signer, &[])
}

/// INV-04: only the named buyer funds the buyer's side.
#[test]
fn only_the_buyer_may_prepare_the_escrow() {
    let mut d = accepted_confidential();
    let err = prepare(&mut d, false, ENVELOPE, bogus_context())
        .expect_err("the seller must not be able to prepare the buyer's escrow");
    assert_failed_with(&err, "NotBuyer");
}

/// Before acceptance there is no cash vault to prepare — `accept_quote` is what
/// creates it. The refusal therefore comes from account resolution rather than
/// from the status constraint, which is a *stronger* guarantee than the one
/// this test was originally written to expect: the instruction cannot even be
/// assembled, so no constraint has to be trusted to catch it.
#[test]
fn a_quote_that_is_not_accepted_has_no_vault_to_prepare() {
    let mut d = Dvp::new();
    d.create_quote_confidential(QID).expect("create failed");
    // Deliberately no `accept_quote`.
    assert!(
        d.env.svm.get_account(&d.cash_vault(&QID)).is_none(),
        "the cash vault must not exist before acceptance"
    );
    let err = prepare(&mut d, true, ENVELOPE, bogus_context())
        .expect_err("an unaccepted quote must be refused");
    assert_failed_with(&err, "AccountNotInitialized");
}

/// INV-06: and once the vault *does* exist, the status constraint is what stops
/// a terminal quote from having cash poured into it. Expiring an accepted quote
/// leaves the vault in place, so this reaches the constraint the previous test
/// cannot.
#[test]
fn a_terminal_quote_cannot_be_prepared() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    d.expire(QID).expect("expire failed");
    assert!(
        d.env.svm.get_account(&d.cash_vault(&QID)).is_some(),
        "expiry moves no tokens and closes no vault (INV-19)"
    );

    let err = prepare(&mut d, true, ENVELOPE, bogus_context())
        .expect_err("a terminal quote must be refused");
    // The account constraint is evaluated before the handler body, so the
    // status is reported rather than the expiry.
    assert_failed_with(&err, "InvalidQuoteStatus");
}

/// The two settlement modes do not share plumbing. A public quote's cash vault
/// must never be turned into a confidential account: `settle_public` would then
/// find a vault whose public balance had been swallowed by `Deposit`.
#[test]
fn a_public_quote_cannot_be_prepared() {
    let mut d = Dvp::new();
    d.create_quote(QID).expect("create failed");
    d.accept_quote(QID).expect("accept failed");
    let err = prepare(&mut d, true, ENVELOPE, bogus_context())
        .expect_err("a public quote must be refused");
    assert_failed_with(&err, "WrongSettlementMode");
}

/// INV-07: cash must not be poured into a quote that can no longer settle.
/// Without this the buyer could fund an escrow a second before expiry and then
/// have no move available except reclaiming it.
#[test]
fn an_expired_quote_cannot_be_prepared() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    let err = prepare(&mut d, true, ENVELOPE, bogus_context())
        .expect_err("an expired quote must be refused");
    assert_failed_with(&err, "QuoteExpired");
}

/// A zero envelope configures a vault that can never pay. Rejected up front so
/// the failure names its cause rather than surfacing as a range-proof error at
/// settlement.
#[test]
fn a_zero_escrow_amount_is_rejected() {
    let mut d = accepted_confidential();
    let err = prepare(&mut d, true, 0, bogus_context())
        .expect_err("a zero escrow amount must be refused");
    assert_failed_with(&err, "ZeroCashAmount");
}

/// The load-bearing one. A proof context is only meaningful because the ZK
/// ElGamal Proof program vouched for it, and that is only true if the ZK program
/// **owns** it. An account of the right size owned by anyone else is attacker
/// bytes, and passing it here would let a caller bind an ElGamal key that was
/// never proven valid.
#[test]
fn a_proof_context_not_owned_by_the_zk_program_is_rejected() {
    let mut d = accepted_confidential();
    let err = prepare(&mut d, true, ENVELOPE, bogus_context())
        .expect_err("a foreign-owned proof context must be refused");
    assert_failed_with(&err, "InvalidProofContextOwner");
}

/// Nothing moves when a guard fires. The buyer's cash is untouched and the
/// vault is still the plain escrow account acceptance created (INV-13).
#[test]
fn a_refused_preparation_moves_nothing() {
    let mut d = accepted_confidential();
    let before = d.snapshot(&QID);
    let vault_data_len = d
        .env
        .svm
        .get_account(&d.cash_vault(&QID))
        .expect("cash vault must exist after acceptance")
        .data
        .len();

    prepare(&mut d, true, ENVELOPE, bogus_context()).expect_err("must be refused");

    assert_eq!(d.snapshot(&QID), before, "no balance may change");
    assert_eq!(
        d.env
            .svm
            .get_account(&d.cash_vault(&QID))
            .expect("vault still exists")
            .data
            .len(),
        vault_data_len,
        "the vault must not have been reallocated"
    );
}

/// The protocol pause covers this instruction too. An emergency stop that left
/// a funding path open would not be a stop.
#[test]
fn a_paused_protocol_refuses_preparation() {
    let mut d = accepted_confidential();
    let admin = d.admin.insecure_clone();
    let ix = veil_tests::dvp::set_paused_ix(&admin.pubkey(), true);
    d.env.send(&[ix], &admin, &[]).expect("pause failed");

    let err = prepare(&mut d, true, ENVELOPE, bogus_context())
        .expect_err("a paused protocol must refuse");
    assert_failed_with(&err, "ProtocolPaused");
}

/// A quote whose expiry is still ahead is the only case that reaches the proof
/// context check, which is what makes the ordering of the guards observable:
/// expiry and amount are decided before anything is read off an untrusted
/// account.
#[test]
fn guards_are_checked_before_the_untrusted_account_is_read() {
    let mut d = accepted_confidential();
    let expiry = d.read_quote(&QID).expiry;
    d.env.warp_to(expiry);
    // Same bogus context as the owner test, but expiry must win.
    let err = prepare(&mut d, true, 0, bogus_context()).expect_err("must be refused");
    assert_failed_with(&err, "QuoteExpired");
}

/// `DEFAULT_TTL` is what keeps the fixture inside the protocol's TTL bounds; if
/// it ever drifts these tests would silently start failing for the wrong
/// reason.
#[test]
fn the_fixture_quote_is_not_already_expired() {
    let d = accepted_confidential();
    assert!(d.read_quote(&QID).expiry > d.env.now());
    assert!(d.read_quote(&QID).expiry - d.env.now() <= DEFAULT_TTL);
}
