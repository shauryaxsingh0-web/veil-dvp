//! INV-22 — binding a confidential transfer to the amount the quote committed to.
//!
//! ## The problem this solves
//!
//! The three standard confidential-transfer proofs prove the transfer is *well
//! formed*: the sender owns the balance, the ciphertexts are valid under all
//! three keys, and no value is created. **None of them says how much was sent.**
//! Without the check in this module a buyer can settle a confidential quote
//! while underpaying, and only the seller's later decryption reveals it.
//!
//! ## The binding
//!
//! A fourth proof, `CiphertextCiphertextEquality`, asserts that two ciphertexts
//! encrypt the same value. We require:
//!
//! * `first_ciphertext  == quote.cash_commitment` — ties the proof to the
//!   immutable, signed quote (the commitment is inside the terms hash, INV-03);
//! * `second_ciphertext == the destination ciphertext of the transfer actually
//!   being submitted` — ties it to *this* transfer.
//!
//! Neither check alone is sufficient. The first without the second proves
//! something about an unrelated ciphertext; the second without the first proves
//! nothing about what was agreed.
//!
//! ## Why the commitment is under the BUYER's vault key
//!
//! `CiphertextCiphertextEqualityProofData::new` requires the **secret key for
//! `first`** and the **opening for `second`**. Only the buyer holds both: they
//! hold the vault's ElGamal secret and they chose the transfer randomness. So
//! `quote.cash_commitment` must be encrypted under the buyer's cash-vault
//! ElGamal key, not the seller's.
//!
//! The seller therefore cannot decrypt the commitment and must verify it **off
//! chain before signing**, by receiving `(amount, opening)` and recomputing the
//! ciphertext. Once signed it is immutable. See `docs/INV22_DESIGN.md`.
//!
//! ## Reconstructing the destination ciphertext
//!
//! A transfer splits its amount into a 16-bit low and a high part, each
//! encrypted as a *grouped* ciphertext under (source, destination, auditor).
//! The destination's own ElGamal ciphertext is
//! `(common_commitment, destination_handle)`, and the full amount recombines as
//! `lo + hi · 2^16` — component by component, on the curve.
//!
//! Everything here fails closed: no unchecked slicing, no unchecked arithmetic,
//! no panicking parse. An invalid compressed point is a rejection, not a crash.

use anchor_lang::prelude::*;
use solana_curve25519::{
    ristretto::{add_ristretto, multiply_ristretto, PodRistrettoPoint},
    scalar::PodScalar,
};

use crate::error::VeilError;

/// The transfer amount's low component is 16 bits, so the high component is
/// scaled by `2^16` when recombining. Read from
/// `spl-token-confidential-transfer-proof-generation`, not guessed.
pub const TRANSFER_AMOUNT_LO_BITS: u32 = 16;

/// A compressed ristretto point, and an ElGamal ciphertext built from two.
const POINT_LEN: usize = 32;
const CIPHERTEXT_LEN: usize = 64;

/// Grouped 3-handle ciphertext:
/// `commitment ‖ handle_source ‖ handle_destination ‖ handle_auditor`.
const GROUPED_LEN: usize = 128;
const GROUPED_COMMITMENT_OFFSET: usize = 0;
const GROUPED_HANDLE_DESTINATION_OFFSET: usize = 64;

/// Body of a `BatchedGroupedCiphertext3HandlesValidityProofContext`:
/// `first_pubkey ‖ second_pubkey ‖ third_pubkey ‖ grouped_lo ‖ grouped_hi`.
pub const VALIDITY_BODY_LEN: usize = POINT_LEN * 3 + GROUPED_LEN * 2;
const VALIDITY_GROUPED_LO_OFFSET: usize = POINT_LEN * 3;
const VALIDITY_GROUPED_HI_OFFSET: usize = POINT_LEN * 3 + GROUPED_LEN;

/// Body of a `CiphertextCiphertextEqualityProofContext`:
/// `first_pubkey ‖ second_pubkey ‖ first_ciphertext ‖ second_ciphertext`.
pub const EQUALITY_BODY_LEN: usize = POINT_LEN * 2 + CIPHERTEXT_LEN * 2;
const EQ_FIRST_PUBKEY: usize = 0;
const EQ_SECOND_PUBKEY: usize = 32;
const EQ_FIRST_CIPHERTEXT: usize = 64;
const EQ_SECOND_CIPHERTEXT: usize = 128;

/// `ProofType::CiphertextCiphertextEquality`.
pub const PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY: u8 = 2;

/// Read a fixed-size window without indexing panics.
fn window<const N: usize>(data: &[u8], offset: usize) -> Result<[u8; N]> {
    let end = offset
        .checked_add(N)
        .ok_or(error!(VeilError::InvalidProofContextLength))?;
    let slice = data
        .get(offset..end)
        .ok_or(error!(VeilError::InvalidProofContextLength))?;
    let mut out = [0u8; N];
    out.copy_from_slice(slice);
    Ok(out)
}

/// `2^16` as a little-endian scalar.
fn two_pow_lo_bits() -> PodScalar {
    let mut s = [0u8; 32];
    // 65_536 == 0x0001_0000, little-endian: byte 2 is 1.
    s[(TRANSFER_AMOUNT_LO_BITS / 8) as usize] = 1;
    PodScalar(s)
}

/// `lo + hi · 2^16`, on the curve, for one ciphertext component.
fn combine_component(lo: [u8; 32], hi: [u8; 32]) -> Result<[u8; 32]> {
    let scaled = multiply_ristretto(&two_pow_lo_bits(), &PodRistrettoPoint(hi))
        .ok_or(error!(VeilError::InvalidCurvePoint))?;
    let sum = add_ristretto(&PodRistrettoPoint(lo), &scaled)
        .ok_or(error!(VeilError::InvalidCurvePoint))?;
    Ok(sum.0)
}

/// Rebuild the destination's ElGamal ciphertext for the **full** transfer
/// amount, from the validity proof context body.
///
/// This is what makes the equality proof mean something about *this* transfer
/// rather than an arbitrary ciphertext the buyer chose.
pub fn reconstruct_destination_ciphertext(validity_body: &[u8]) -> Result<[u8; CIPHERTEXT_LEN]> {
    require!(
        validity_body.len() >= VALIDITY_BODY_LEN,
        VeilError::MalformedGroupedCiphertext
    );

    let lo_commitment: [u8; 32] = window(
        validity_body,
        VALIDITY_GROUPED_LO_OFFSET + GROUPED_COMMITMENT_OFFSET,
    )?;
    let lo_handle: [u8; 32] = window(
        validity_body,
        VALIDITY_GROUPED_LO_OFFSET + GROUPED_HANDLE_DESTINATION_OFFSET,
    )?;
    let hi_commitment: [u8; 32] = window(
        validity_body,
        VALIDITY_GROUPED_HI_OFFSET + GROUPED_COMMITMENT_OFFSET,
    )?;
    let hi_handle: [u8; 32] = window(
        validity_body,
        VALIDITY_GROUPED_HI_OFFSET + GROUPED_HANDLE_DESTINATION_OFFSET,
    )?;

    let commitment = combine_component(lo_commitment, hi_commitment)?;
    let handle = combine_component(lo_handle, hi_handle)?;

    let mut out = [0u8; CIPHERTEXT_LEN];
    out[..32].copy_from_slice(&commitment);
    out[32..].copy_from_slice(&handle);
    Ok(out)
}

/// Everything the amount binding needs, so a caller cannot forget an argument.
pub struct AmountBinding<'a> {
    /// Owner of the equality proof-context account.
    pub equality_owner: &'a Pubkey,
    /// Full account data of the equality proof context.
    pub equality_data: &'a [u8],
    /// Body (post-header) of the already-validated validity proof context.
    pub validity_body: &'a [u8],
    /// ElGamal key configured on the quote's cash vault (the buyer's).
    pub vault_elgamal_pubkey: &'a [u8; 32],
    /// ElGamal key configured on the seller's destination account.
    pub destination_elgamal_pubkey: &'a [u8; 32],
    /// The immutable commitment from the signed quote.
    pub cash_commitment: &'a [u8; 64],
    /// The ZK ElGamal Proof program.
    pub proof_program: &'a Pubkey,
}

/// Byte offset of the proof body inside a `ProofContextState` account:
/// `authority(32) ‖ proof_type(1) ‖ body`.
pub const CONTEXT_BODY_OFFSET: usize = 33;
const CONTEXT_PROOF_TYPE_OFFSET: usize = 32;

/// Enforce INV-22.
///
/// Returns `Ok(())` only when the equality proof simultaneously binds the
/// signed quote's commitment and the destination ciphertext of the transfer
/// being submitted, under the two expected keys.
pub fn verify_amount_binding(b: &AmountBinding) -> Result<()> {
    // A context account the ZK program does not own is just bytes an attacker
    // wrote. This check is what makes everything below meaningful.
    require_keys_eq!(
        *b.equality_owner,
        *b.proof_program,
        VeilError::InvalidProofContextOwner
    );
    require!(
        b.equality_data.len() >= CONTEXT_BODY_OFFSET + EQUALITY_BODY_LEN,
        VeilError::InvalidProofContextLength
    );
    require!(
        b.equality_data[CONTEXT_PROOF_TYPE_OFFSET] == PROOF_TYPE_CIPHERTEXT_CIPHERTEXT_EQUALITY,
        VeilError::InvalidProofContextType
    );

    let body = b
        .equality_data
        .get(CONTEXT_BODY_OFFSET..)
        .ok_or(error!(VeilError::InvalidProofContextLength))?;

    let first_pubkey: [u8; 32] = window(body, EQ_FIRST_PUBKEY)?;
    let second_pubkey: [u8; 32] = window(body, EQ_SECOND_PUBKEY)?;
    let first_ciphertext: [u8; 64] = window(body, EQ_FIRST_CIPHERTEXT)?;
    let second_ciphertext: [u8; 64] = window(body, EQ_SECOND_CIPHERTEXT)?;

    // Whose balance the commitment is about.
    require!(
        first_pubkey == *b.vault_elgamal_pubkey,
        VeilError::AmountBindingSourceKeyMismatch
    );
    // Who is being paid.
    require!(
        second_pubkey == *b.destination_elgamal_pubkey,
        VeilError::AmountBindingDestinationKeyMismatch
    );
    // Ties the proof to the SIGNED quote. Without this the buyer could commit
    // to any amount they liked at settlement time.
    require!(
        first_ciphertext == *b.cash_commitment,
        VeilError::AmountBindingCommitmentMismatch
    );
    // Ties the proof to the transfer ACTUALLY being submitted. Without this the
    // buyer could prove equality against a ciphertext they never sent.
    let expected = reconstruct_destination_ciphertext(b.validity_body)?;
    require!(
        second_ciphertext == expected,
        VeilError::AmountBindingTransferMismatch
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_is_two_to_the_sixteenth_little_endian() {
        let s = two_pow_lo_bits();
        assert_eq!(s.0[2], 1, "2^16 sets byte 2 in little-endian");
        assert!(s.0.iter().enumerate().all(|(i, b)| i == 2 || *b == 0));
    }

    #[test]
    fn window_refuses_to_read_past_the_end() {
        let data = [0u8; 10];
        assert!(window::<32>(&data, 0).is_err());
        assert!(window::<4>(&data, 8).is_err());
        assert!(window::<4>(&data, 0).is_ok());
    }

    #[test]
    fn reconstruct_rejects_a_short_validity_body() {
        assert!(reconstruct_destination_ciphertext(&[0u8; 10]).is_err());
        assert!(reconstruct_destination_ciphertext(&[]).is_err());
    }

    #[test]
    fn layout_constants_match_the_measured_account_sizes() {
        // Confirmed against the on-chain accounts measured in
        // artifacts/m4-context-replay.json: validity 385 B, and the equality
        // context account is 225 B.
        assert_eq!(CONTEXT_BODY_OFFSET + VALIDITY_BODY_LEN, 385);
        assert_eq!(CONTEXT_BODY_OFFSET + EQUALITY_BODY_LEN, 225);
    }
}
