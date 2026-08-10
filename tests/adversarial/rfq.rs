//! Milestone 3 — offchain RFQ attacks that must fail.
//!
//! Control for every test here: `a_correctly_signed_rfq_creates_the_quote` in
//! `integration/rfq.rs`, which uses the same fixture and the same amounts.

use anchor_lang::solana_program::instruction::Instruction;
use solana_signer::Signer;
use veil_tests::assert_failed_with;
use veil_tests::dvp::*;
use veil_tests::rfq::*;

const QID: [u8; 32] = [31u8; 32];

/// Build the create instruction for the standard demo quote.
fn create_ix(d: &Dvp, quote_id: [u8; 32], expiry: i64) -> Instruction {
    create_quote_signed_ix(
        &d.seller.pubkey(),
        &d.bond_mint,
        &d.cash_mint,
        &d.seller_bond,
        quote_id,
        d.buyer.pubkey(),
        QUOTE_BONDS,
        QUOTE_CASH,
        expiry,
        d.bond_extras(
            &d.seller.pubkey(),
            &quote_pda(&d.seller.pubkey(), &quote_id),
        ),
    )
}

// ===========================================================================
// Presence and position of the verification instruction
// ===========================================================================

#[test]
fn a_quote_with_no_verification_instruction_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let ix = create_ix(&d, QID, expiry);
    let seller = d.seller.insecure_clone();

    let err = d
        .env
        .send(&[ix], &seller, &[])
        .expect_err("no preceding Ed25519 instruction");
    assert_failed_with(&err, "MissingSignatureVerification");
    assert!(!d.quote_exists(QID));
}

/// Position is deterministic: the verification must *precede* the quote.
#[test]
fn a_verification_instruction_placed_after_the_quote_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let hash = d.demo_terms_hash(&QID, expiry);
    let seller = d.seller.insecure_clone();

    let verify = ed25519_verify_ix(&seller, &hash);
    let create = create_ix(&d, QID, expiry);

    let err = d
        .env
        .send(&[create, verify], &seller, &[])
        .expect_err("the verification must come first");
    assert_failed_with(&err, "MissingSignatureVerification");
    assert!(!d.quote_exists(QID));
}

/// A valid signature that is simply too far away does not count.
#[test]
fn a_verification_instruction_not_immediately_preceding_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let hash = d.demo_terms_hash(&QID, expiry);
    let seller = d.seller.insecure_clone();

    let verify = ed25519_verify_ix(&seller, &hash);
    // A harmless instruction wedged between the two.
    let filler = anchor_lang::solana_program::system_instruction::transfer(
        &seller.pubkey(),
        &d.buyer.pubkey(),
        1,
    );
    let create = create_ix(&d, QID, expiry);

    let err = d
        .env
        .send(&[verify, filler, create], &seller, &[])
        .expect_err("only the immediately preceding instruction is inspected");
    assert_failed_with(&err, "WrongSignatureVerificationProgram");
    assert!(!d.quote_exists(QID));
}

#[test]
fn an_unrelated_program_in_the_preceding_slot_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();

    let filler = anchor_lang::solana_program::system_instruction::transfer(
        &seller.pubkey(),
        &d.buyer.pubkey(),
        1,
    );
    let create = create_ix(&d, QID, expiry);

    let err = d
        .env
        .send(&[filler, create], &seller, &[])
        .expect_err("a system transfer is not a signature verification");
    assert_failed_with(&err, "WrongSignatureVerificationProgram");
}

// ===========================================================================
// What was signed
// ===========================================================================

#[test]
fn a_signature_over_modified_terms_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();

    // The seller signed for 100 bonds...
    let signed_hash = d.demo_terms_hash(&QID, expiry);
    let verify = ed25519_verify_ix(&seller, &signed_hash);

    // ...but the instruction asks for 50.
    let create = create_quote_signed_ix(
        &seller.pubkey(),
        &d.bond_mint,
        &d.cash_mint,
        &d.seller_bond,
        QID,
        d.buyer.pubkey(),
        50,
        QUOTE_CASH,
        expiry,
        d.bond_extras(&seller.pubkey(), &quote_pda(&seller.pubkey(), &QID)),
    );

    let err = d
        .env
        .send(&[verify, create], &seller, &[])
        .expect_err("terms must match what was signed");
    assert_failed_with(&err, "SignatureMessageMismatch");
    assert!(!d.quote_exists(QID));
}

#[test]
fn a_signature_by_the_wrong_key_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let hash = d.demo_terms_hash(&QID, expiry);

    // The buyer signs the seller's terms.
    let buyer = d.buyer.insecure_clone();
    let verify = ed25519_verify_ix(&buyer, &hash);
    let create = create_ix(&d, QID, expiry);

    // The buyer is NOT a transaction signer here — an Ed25519 precompile
    // signature lives in instruction data, not in the transaction's signer set.
    // That is exactly why the program must check *whose* key is in the
    // precompile instruction rather than trusting the transaction signers.
    let seller = d.seller.insecure_clone();
    let err = d
        .env
        .send(&[verify, create], &seller, &[])
        .expect_err("only the seller's signature counts");
    assert_failed_with(&err, "SignatureSignerMismatch");
}

#[test]
fn a_signature_for_another_cluster_domain_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();

    let other_domain = [0xAAu8; 32];
    let hash = terms_hash(
        &QID,
        &seller.pubkey(),
        &d.buyer.pubkey(),
        &d.bond_mint,
        &d.cash_mint,
        QUOTE_BONDS,
        QUOTE_CASH,
        expiry,
        &other_domain,
    );
    let verify = ed25519_verify_ix(&seller, &hash);
    let create = create_ix(&d, QID, expiry);

    let err = d
        .env
        .send(&[verify, create], &seller, &[])
        .expect_err("a quote signed for another cluster must not work here");
    assert_failed_with(&err, "SignatureMessageMismatch");
}

#[test]
fn a_signature_for_another_program_deployment_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();

    let hash = terms_hash_for_program(
        &eligibility_hook::ID, // some other program
        &QID,
        &seller.pubkey(),
        &d.buyer.pubkey(),
        &d.bond_mint,
        &d.cash_mint,
        QUOTE_BONDS,
        QUOTE_CASH,
        expiry,
        &DOMAIN,
    );
    let verify = ed25519_verify_ix(&seller, &hash);
    let create = create_ix(&d, QID, expiry);

    let err = d
        .env
        .send(&[verify, create], &seller, &[])
        .expect_err("a quote signed for another deployment must not work here");
    assert_failed_with(&err, "SignatureMessageMismatch");
}

#[test]
fn a_signature_for_another_nonce_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();

    let other_qid = [32u8; 32];
    let hash = d.demo_terms_hash(&other_qid, expiry);
    let verify = ed25519_verify_ix(&seller, &hash);
    let create = create_ix(&d, QID, expiry);

    let err = d
        .env
        .send(&[verify, create], &seller, &[])
        .expect_err("the nonce is bound into the signature");
    assert_failed_with(&err, "SignatureMessageMismatch");
}

/// Account substitution: a different bond mint than the one signed for.
#[test]
fn substituting_the_bond_mint_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();
    let issuer = d.issuer.insecure_clone();

    let hash = d.demo_terms_hash(&QID, expiry);
    let verify = ed25519_verify_ix(&seller, &hash);

    let fake_mint = d.env.create_mint(&issuer, &issuer.pubkey(), BOND_DECIMALS);
    let create = create_quote_signed_ix(
        &seller.pubkey(),
        &fake_mint,
        &d.cash_mint,
        &d.seller_bond,
        QID,
        d.buyer.pubkey(),
        QUOTE_BONDS,
        QUOTE_CASH,
        expiry,
        Vec::new(),
    );

    assert!(
        d.env.send(&[verify, create], &seller, &[]).is_err(),
        "a substituted mint must not be creatable from this signature"
    );
    assert!(!d.quote_exists(QID));
}

// ===========================================================================
// Malformed verification instructions
// ===========================================================================

/// **The cross-instruction attack.** A precompile instruction may name a
/// *different* instruction as the source of its message. If we trusted the
/// bytes at `message_data_offset` we would be reading something the runtime
/// never verified.
#[test]
fn a_signature_referencing_another_instruction_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();
    let hash = d.demo_terms_hash(&QID, expiry);

    let mut parts = Ed25519Parts::canonical(&seller, &hash);
    parts.message_instruction_index = 0; // not SELF_IX
    let verify = parts.build();
    let create = create_ix(&d, QID, expiry);

    assert!(
        d.env.send(&[verify, create], &seller, &[]).is_err(),
        "a non-self-contained signature must be rejected"
    );
    assert!(!d.quote_exists(QID));
}

#[test]
fn a_multi_signature_verification_instruction_fails() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();
    let hash = d.demo_terms_hash(&QID, expiry);

    let mut parts = Ed25519Parts::canonical(&seller, &hash);
    parts.num_signatures = 2;
    let verify = parts.build();
    let create = create_ix(&d, QID, expiry);

    assert!(
        d.env.send(&[verify, create], &seller, &[]).is_err(),
        "we inspect one signature record; more than one must be refused"
    );
}

#[test]
fn non_canonical_offsets_fail() {
    let mut d = Dvp::new_hooked();
    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();
    let hash = d.demo_terms_hash(&QID, expiry);

    let mut parts = Ed25519Parts::canonical(&seller, &hash);
    parts.public_key_offset += 1; // shifted layout
    let verify = parts.build();
    let create = create_ix(&d, QID, expiry);

    assert!(
        d.env.send(&[verify, create], &seller, &[]).is_err(),
        "a non-canonical layout must be refused"
    );
}

// ===========================================================================
// Replay and duplication
// ===========================================================================

/// The same signature cannot mint a second quote: the nonce is inside the hash,
/// and the PDA seeds make the address unique anyway.
#[test]
fn a_signature_cannot_be_replayed_for_a_second_quote() {
    let mut d = Dvp::new_hooked();
    d.create_quote_signed(QID).expect("first signed quote");

    let expiry = d.env.now() + DEFAULT_TTL;
    let seller = d.seller.insecure_clone();
    let first_hash = d.demo_terms_hash(&QID, expiry);
    let verify = ed25519_verify_ix(&seller, &first_hash);

    // Reuse the signature, but for a different quote_id.
    let second_qid = [33u8; 32];
    let create = create_ix(&d, second_qid, expiry);

    let err = d
        .env
        .send(&[verify, create], &seller, &[])
        .expect_err("a signature is bound to one nonce");
    assert_failed_with(&err, "SignatureMessageMismatch");
    assert!(!d.quote_exists(second_qid));
}

#[test]
fn a_duplicate_quote_id_fails_even_with_a_valid_signature() {
    let mut d = Dvp::new_hooked();
    d.create_quote_signed(QID).expect("first signed quote");

    assert!(
        d.create_quote_signed(QID).is_err(),
        "the quote PDA already exists"
    );
}

#[test]
fn an_expired_expiry_is_rejected_before_the_signature_is_consulted() {
    let mut d = Dvp::new_hooked();
    let seller = d.seller.insecure_clone();
    let past = d.env.now() - 1;

    let hash = d.demo_terms_hash(&QID, past);
    let verify = ed25519_verify_ix(&seller, &hash);
    let create = create_ix(&d, QID, past);

    let err = d
        .env
        .send(&[verify, create], &seller, &[])
        .expect_err("an expiry in the past is never valid, signed or not");
    assert_failed_with(&err, "ExpiryInPast");
}
