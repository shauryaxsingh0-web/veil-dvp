//! INV-22 — host-side tests for exact confidential payment binding.
//!
//! These build **real ElGamal ciphertexts** with `solana-zk-sdk` and feed them
//! through the same `confidential_binding` code the on-chain program runs. That
//! is possible because `solana-curve25519` ships both a host (dalek) and an SBF
//! (syscall) implementation, so the arithmetic under test is byte-identical to
//! what executes on chain.
//!
//! The load-bearing case is `underpayment_is_rejected`: a **mathematically
//! valid** confidential transfer for a smaller amount must not satisfy the
//! quote's commitment. That is the whole point of INV-22.
//!
//! No opening, secret key or plaintext is written to a file or an artifact by
//! anything here.

use solana_zk_sdk::encryption::{
    elgamal::{ElGamalCiphertext, ElGamalKeypair, ElGamalPubkey},
    pedersen::{Pedersen, PedersenOpening},
};
use veil_settlement::confidential_binding::{
    reconstruct_destination_ciphertext, verify_amount_binding, AmountBinding, CONTEXT_BODY_OFFSET,
    EQUALITY_BODY_LEN, PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY, VALIDITY_BODY_LEN,
};

const ZK_PROGRAM: anchor_lang::solana_program::pubkey::Pubkey =
    solana_sdk_ids::zk_elgamal_proof_program::ID;

/// A grouped 3-handle ciphertext, laid out the way the ZK program stores it:
/// `commitment ‖ handle_source ‖ handle_destination ‖ handle_auditor`.
fn grouped(
    amount: u64,
    source: &ElGamalPubkey,
    dest: &ElGamalPubkey,
    auditor: &ElGamalPubkey,
    opening: &PedersenOpening,
) -> [u8; 128] {
    let commitment = Pedersen::with(amount, opening);
    let mut out = [0u8; 128];
    out[0..32].copy_from_slice(&commitment.get_point().compress().to_bytes());
    out[32..64].copy_from_slice(
        &source
            .decrypt_handle(opening)
            .get_point()
            .compress()
            .to_bytes(),
    );
    out[64..96].copy_from_slice(
        &dest
            .decrypt_handle(opening)
            .get_point()
            .compress()
            .to_bytes(),
    );
    out[96..128].copy_from_slice(
        &auditor
            .decrypt_handle(opening)
            .get_point()
            .compress()
            .to_bytes(),
    );
    out
}

/// A validity proof-context body for a transfer of `amount`, split lo/hi the
/// way Token-2022 splits it.
fn validity_body(
    amount: u64,
    source: &ElGamalPubkey,
    dest: &ElGamalPubkey,
    auditor: &ElGamalPubkey,
) -> (Vec<u8>, ElGamalCiphertext) {
    let lo = amount & 0xFFFF;
    let hi = amount >> 16;
    let (o_lo, o_hi) = (PedersenOpening::new_rand(), PedersenOpening::new_rand());

    let g_lo = grouped(lo, source, dest, auditor, &o_lo);
    let g_hi = grouped(hi, source, dest, auditor, &o_hi);

    let mut body = Vec::with_capacity(VALIDITY_BODY_LEN);
    body.extend_from_slice(&<[u8; 32]>::from(source));
    body.extend_from_slice(&<[u8; 32]>::from(dest));
    body.extend_from_slice(&<[u8; 32]>::from(auditor));
    body.extend_from_slice(&g_lo);
    body.extend_from_slice(&g_hi);

    // Independently compute what the destination ciphertext for the FULL amount
    // should be, using the SDK rather than the code under test.
    let ct_lo = ElGamalCiphertext {
        commitment: Pedersen::with(lo, &o_lo),
        handle: dest.decrypt_handle(&o_lo),
    };
    let ct_hi = ElGamalCiphertext {
        commitment: Pedersen::with(hi, &o_hi),
        handle: dest.decrypt_handle(&o_hi),
    };
    let expected = ct_lo + ct_hi * curve25519_dalek::scalar::Scalar::from(1u64 << 16);
    (body, expected)
}

/// A `ProofContextState` account holding a ciphertext-ciphertext equality
/// context.
fn equality_account(
    first_pubkey: &ElGamalPubkey,
    second_pubkey: &ElGamalPubkey,
    first_ciphertext: &[u8; 64],
    second_ciphertext: &[u8; 64],
    proof_type: u8,
) -> Vec<u8> {
    let mut data = vec![0u8; CONTEXT_BODY_OFFSET + EQUALITY_BODY_LEN];
    data[32] = proof_type;
    let b = CONTEXT_BODY_OFFSET;
    data[b..b + 32].copy_from_slice(&<[u8; 32]>::from(first_pubkey));
    data[b + 32..b + 64].copy_from_slice(&<[u8; 32]>::from(second_pubkey));
    data[b + 64..b + 128].copy_from_slice(first_ciphertext);
    data[b + 128..b + 192].copy_from_slice(second_ciphertext);
    data
}

struct Fixture {
    vault: ElGamalKeypair,
    seller: ElGamalKeypair,
    auditor: ElGamalKeypair,
    amount: u64,
    validity: Vec<u8>,
    /// The destination ciphertext for `amount`, computed independently.
    expected_dest: [u8; 64],
    /// `quote.cash_commitment`: `amount` under the BUYER's vault key.
    commitment: [u8; 64],
}

fn fixture(amount: u64) -> Fixture {
    let vault = ElGamalKeypair::new_rand();
    let seller = ElGamalKeypair::new_rand();
    let auditor = ElGamalKeypair::new_rand();
    let (validity, expected) =
        validity_body(amount, vault.pubkey(), seller.pubkey(), auditor.pubkey());
    let commitment: [u8; 64] = vault.pubkey().encrypt(amount).to_bytes();
    Fixture {
        vault,
        seller,
        auditor,
        amount,
        validity,
        expected_dest: expected.to_bytes(),
        commitment,
    }
}

fn binding<'a>(
    f: &'a Fixture,
    equality: &'a [u8],
    owner: &'a anchor_lang::solana_program::pubkey::Pubkey,
    vault_key: &'a [u8; 32],
    dest_key: &'a [u8; 32],
    commitment: &'a [u8; 64],
) -> AmountBinding<'a> {
    AmountBinding {
        equality_owner: owner,
        equality_data: equality,
        validity_body: &f.validity,
        vault_elgamal_pubkey: vault_key,
        destination_elgamal_pubkey: dest_key,
        cash_commitment: commitment,
        proof_program: &ZK_PROGRAM,
    }
}

fn keys(f: &Fixture) -> ([u8; 32], [u8; 32]) {
    (
        <[u8; 32]>::from(f.vault.pubkey()),
        <[u8; 32]>::from(f.seller.pubkey()),
    )
}

// ------------------------------------------------------- recombination ------

/// Case 13 — The on-chain recombination must match an independently generated
/// ciphertext built with the SDK.
#[test]
fn recombination_matches_an_independently_generated_ciphertext() {
    let f = fixture(125_250_000);
    let got = reconstruct_destination_ciphertext(&f.validity).expect("reconstruct");
    assert_eq!(got, f.expected_dest, "lo + hi*2^16 must match the SDK");
}

/// Case 14 — An amount below 2^16 has a zero high component.
#[test]
fn zero_high_component_is_handled() {
    let f = fixture(1_234); // < 2^16, so hi == 0
    let got = reconstruct_destination_ciphertext(&f.validity).expect("reconstruct");
    assert_eq!(got, f.expected_dest);
}

/// Case 12 — A malformed grouped ciphertext is rejected, not panicked on.
#[test]
fn malformed_grouped_ciphertext_is_rejected() {
    assert!(reconstruct_destination_ciphertext(&[]).is_err());
    assert!(reconstruct_destination_ciphertext(&[0u8; 100]).is_err());
    let f = fixture(1_000);
    let truncated = &f.validity[..f.validity.len() - 1];
    assert!(reconstruct_destination_ciphertext(truncated).is_err());
}

/// Case 11 — An invalid compressed curve point fails closed.
#[test]
fn invalid_compressed_point_is_rejected() {
    let f = fixture(1_000);
    let mut bad = f.validity.clone();
    // 0xFF.. is not a canonical compressed ristretto encoding.
    let lo_commitment = 96;
    for b in bad[lo_commitment..lo_commitment + 32].iter_mut() {
        *b = 0xFF;
    }
    assert!(
        reconstruct_destination_ciphertext(&bad).is_err(),
        "an invalid point must fail, not silently produce a value"
    );
}

// ------------------------------------------------------------- positive -----

/// Case 1 — The honest case.
#[test]
fn correct_binding_is_accepted() {
    let f = fixture(125_250_000);
    let (vk, sk) = keys(&f);
    let eq = equality_account(
        f.vault.pubkey(),
        f.seller.pubkey(),
        &f.commitment,
        &f.expected_dest,
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );
    verify_amount_binding(&binding(&f, &eq, &ZK_PROGRAM, &vk, &sk, &f.commitment))
        .expect("the honest binding must verify");
}

// ------------------------------------------------- INV-22 core acceptance ---

/// Case 2, **the load-bearing test**. A mathematically valid confidential transfer
/// for a SMALLER amount must not satisfy the quote's commitment.
#[test]
fn underpayment_is_rejected() {
    let agreed = 125_250_000u64;
    let underpaid = 1_000_000u64;

    // The quote commits to the agreed price, under the buyer's vault key.
    let honest = fixture(agreed);
    let (vk, sk) = keys(&honest);

    // The buyer instead builds a perfectly valid transfer for far less, to the
    // same seller, under the same keys.
    let (cheap_validity, cheap_dest) = validity_body(
        underpaid,
        honest.vault.pubkey(),
        honest.seller.pubkey(),
        honest.auditor.pubkey(),
    );

    // And an equality proof that honestly describes THAT transfer.
    let eq = equality_account(
        honest.vault.pubkey(),
        honest.seller.pubkey(),
        &honest.vault.pubkey().encrypt(underpaid).to_bytes(),
        &cheap_dest.to_bytes(),
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );

    let mut b = binding(&honest, &eq, &ZK_PROGRAM, &vk, &sk, &honest.commitment);
    b.validity_body = &cheap_validity;

    // Everything about the underpaying transfer is internally consistent. It is
    // rejected because its commitment is not the one the seller signed.
    assert!(
        verify_amount_binding(&b).is_err(),
        "INV-22 FAILED: a valid transfer for {underpaid} satisfied a quote for {agreed}"
    );
}

/// Case 3 — The same in the other direction.
#[test]
fn overpayment_is_rejected() {
    let honest = fixture(125_250_000);
    let (vk, sk) = keys(&honest);
    let over = 999_000_000u64;
    let (rich_validity, rich_dest) = validity_body(
        over,
        honest.vault.pubkey(),
        honest.seller.pubkey(),
        honest.auditor.pubkey(),
    );
    let eq = equality_account(
        honest.vault.pubkey(),
        honest.seller.pubkey(),
        &honest.vault.pubkey().encrypt(over).to_bytes(),
        &rich_dest.to_bytes(),
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );
    let mut b = binding(&honest, &eq, &ZK_PROGRAM, &vk, &sk, &honest.commitment);
    b.validity_body = &rich_validity;
    assert!(verify_amount_binding(&b).is_err());
}

// ------------------------------------------------------------- negatives ----

/// Case 4 — A proof about another quote's commitment.
#[test]
fn another_quote_commitment_is_rejected() {
    let f = fixture(125_250_000);
    let other = fixture(125_250_000); // same amount, different randomness
    let (vk, sk) = keys(&f);
    let eq = equality_account(
        f.vault.pubkey(),
        f.seller.pubkey(),
        &other.commitment,
        &f.expected_dest,
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );
    assert!(
        verify_amount_binding(&binding(&f, &eq, &ZK_PROGRAM, &vk, &sk, &f.commitment)).is_err()
    );
}

/// Case 5 — A proof naming a different seller destination key.
#[test]
fn another_destination_key_is_rejected() {
    let f = fixture(125_250_000);
    let stranger = ElGamalKeypair::new_rand();
    let (vk, sk) = keys(&f);
    let eq = equality_account(
        f.vault.pubkey(),
        stranger.pubkey(),
        &f.commitment,
        &f.expected_dest,
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );
    assert!(
        verify_amount_binding(&binding(&f, &eq, &ZK_PROGRAM, &vk, &sk, &f.commitment)).is_err()
    );
}

/// Case 6 — A proof naming a different buyer vault key.
#[test]
fn another_vault_key_is_rejected() {
    let f = fixture(125_250_000);
    let stranger = ElGamalKeypair::new_rand();
    let (vk, sk) = keys(&f);
    let eq = equality_account(
        stranger.pubkey(),
        f.seller.pubkey(),
        &f.commitment,
        &f.expected_dest,
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );
    assert!(
        verify_amount_binding(&binding(&f, &eq, &ZK_PROGRAM, &vk, &sk, &f.commitment)).is_err()
    );
}

/// Case 7 — A proof about a destination ciphertext that is not this transfer's.
#[test]
fn another_destination_ciphertext_is_rejected() {
    let f = fixture(125_250_000);
    let other = fixture(125_250_000);
    let (vk, sk) = keys(&f);
    let eq = equality_account(
        f.vault.pubkey(),
        f.seller.pubkey(),
        &f.commitment,
        &other.expected_dest,
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );
    assert!(
        verify_amount_binding(&binding(&f, &eq, &ZK_PROGRAM, &vk, &sk, &f.commitment)).is_err()
    );
}

/// Case 8 — Wrong proof type.
#[test]
fn wrong_proof_type_is_rejected() {
    let f = fixture(125_250_000);
    let (vk, sk) = keys(&f);
    for wrong in [0u8, 1, 3, 7, 12] {
        let eq = equality_account(
            f.vault.pubkey(),
            f.seller.pubkey(),
            &f.commitment,
            &f.expected_dest,
            wrong,
        );
        assert!(
            verify_amount_binding(&binding(&f, &eq, &ZK_PROGRAM, &vk, &sk, &f.commitment)).is_err(),
            "proof type {wrong} must be rejected"
        );
    }
}

/// Case 9 — An account the ZK program does not own is just attacker-written bytes.
#[test]
fn wrong_proof_program_owner_is_rejected() {
    let f = fixture(125_250_000);
    let (vk, sk) = keys(&f);
    let eq = equality_account(
        f.vault.pubkey(),
        f.seller.pubkey(),
        &f.commitment,
        &f.expected_dest,
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );
    let impostor = anchor_lang::solana_program::pubkey::Pubkey::new_unique();
    assert!(verify_amount_binding(&binding(&f, &eq, &impostor, &vk, &sk, &f.commitment)).is_err());
}

/// Case 10 — A truncated context is rejected rather than read past its end.
#[test]
fn truncated_context_is_rejected() {
    let f = fixture(125_250_000);
    let (vk, sk) = keys(&f);
    let full = equality_account(
        f.vault.pubkey(),
        f.seller.pubkey(),
        &f.commitment,
        &f.expected_dest,
        PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
    );
    for cut in [0usize, 1, 33, 100, full.len() - 1] {
        let eq = &full[..cut];
        assert!(
            verify_amount_binding(&binding(&f, eq, &ZK_PROGRAM, &vk, &sk, &f.commitment)).is_err(),
            "a {cut}-byte context must be rejected"
        );
    }
}

/// The amount is never recoverable from anything this module handles: the
/// commitment and the reconstructed ciphertext are both ciphertexts.
#[test]
fn no_plaintext_amount_is_derivable_from_the_bound_values() {
    let f = fixture(125_250_000);
    let amount_le = f.amount.to_le_bytes();
    assert!(
        !f.commitment.windows(8).any(|w| w == amount_le),
        "the commitment must not contain the plaintext amount"
    );
    assert!(
        !f.expected_dest.windows(8).any(|w| w == amount_le),
        "the destination ciphertext must not contain the plaintext amount"
    );
}

// ------------------------------------------- terms-fingerprint regressions --

/// Case 15 — Changing the cash commitment must change the signed fingerprint, or the
/// buyer could swap the committed amount after the seller signed.
#[test]
fn terms_fingerprint_changes_when_the_cash_commitment_changes() {
    use anchor_lang::solana_program::pubkey::Pubkey;
    use veil_settlement::state::{compute_terms_hash, SettlementMode, TermsInput};

    let (program_id, domain) = (Pubkey::new_unique(), [9u8; 32]);
    let (quote_id, seller, buyer) = ([1u8; 32], Pubkey::new_unique(), Pubkey::new_unique());
    let (bond_mint, cash_mint) = (Pubkey::new_unique(), Pubkey::new_unique());

    let hash_with = |commitment: &[u8; 64]| {
        compute_terms_hash(&TermsInput {
            program_id: &program_id,
            cluster_domain: &domain,
            quote_id: &quote_id,
            seller: &seller,
            buyer: &buyer,
            bond_mint: &bond_mint,
            cash_mint: &cash_mint,
            bond_amount: 10,
            cash_amount: 0,
            cash_commitment: commitment,
            expiry: 1_800_000_000,
            settlement_mode: SettlementMode::ConfidentialCash,
        })
    };

    let a = hash_with(&[7u8; 64]);
    let mut other = [7u8; 64];
    other[63] ^= 0x01; // one bit
    assert_ne!(
        a,
        hash_with(&other),
        "a one-bit change in the commitment must change the fingerprint"
    );
}

/// Case 16 — Threading `cash_commitment` through `QuoteParams` must NOT have changed
/// the fingerprint of an existing PUBLIC quote. Pinned as a golden value so a
/// future refactor cannot silently invalidate every signed public RFQ.
#[test]
fn public_quote_fingerprints_are_unchanged() {
    use anchor_lang::solana_program::pubkey::Pubkey;
    use veil_settlement::state::{compute_terms_hash, SettlementMode, TermsInput};

    let h = compute_terms_hash(&TermsInput {
        program_id: &Pubkey::new_from_array([1u8; 32]),
        cluster_domain: &[2u8; 32],
        quote_id: &[3u8; 32],
        seller: &Pubkey::new_from_array([4u8; 32]),
        buyer: &Pubkey::new_from_array([5u8; 32]),
        bond_mint: &Pubkey::new_from_array([6u8; 32]),
        cash_mint: &Pubkey::new_from_array([7u8; 32]),
        bond_amount: 100,
        cash_amount: 250_000,
        // A public quote carries no commitment, exactly as before this change.
        cash_commitment: &[0u8; 64],
        expiry: 1_900_000_000,
        settlement_mode: SettlementMode::Public,
    });
    // Golden value captured after the QuoteParams change; if this test ever
    // fails, a public quote's economic fingerprint moved and every previously
    // signed public RFQ is invalidated.
    assert_eq!(
        hex(&h),
        "51a2ed289c74c1b0fe09caf29a3cd3a3cf4476628369815a1299118643f74a43",
        "a PUBLIC quote's economic fingerprint moved — every previously signed \
         public RFQ would be invalidated"
    );
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
