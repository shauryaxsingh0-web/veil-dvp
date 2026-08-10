//! Offchain request-for-quote: verifying a seller's Ed25519 signature over the
//! terms hash.
//!
//! ## Why the native program, and no homemade cryptography
//!
//! A Solana program cannot verify an Ed25519 signature itself at any sane
//! compute cost. The runtime provides a **native precompile** at
//! `Ed25519SigVerify111111111111111111111111111` which verifies signatures as a
//! side effect of the transaction being accepted at all: if the signature is
//! bad, the *transaction* fails before any program runs.
//!
//! That inverts the usual verification pattern. We never "check a signature".
//! We check that **the right precompile instruction is present in this
//! transaction, and that it verified the thing we care about**. The precompile
//! already guarantees the signature is valid; our job is to make sure it is not
//! validating something else.
//!
//! ## The instruction layout we parse
//!
//! Fixed by the runtime (`solana-ed25519-program`):
//!
//! ```text
//! offset  size  field
//!      0     1  num_signatures
//!      1     1  padding
//!      2     2  signature_offset
//!      4     2  signature_instruction_index
//!      6     2  public_key_offset
//!      8     2  public_key_instruction_index
//!     10     2  message_data_offset
//!     12     2  message_data_size
//!     14     2  message_instruction_index
//!     16    32  public key          (where new_ed25519_instruction puts it)
//!     48    64  signature
//!    112     N  message
//! ```
//!
//! ## The check that actually matters
//!
//! The three `*_instruction_index` fields let a signature's public key,
//! signature bytes and message each be pulled from **a different instruction**
//! in the transaction. That is a genuine attack surface: an attacker could
//! present a precompile instruction that verifies a real signature over a
//! message living in some other instruction's data, while we naively read the
//! bytes at `message_data_offset` *within the precompile instruction* and
//! conclude something different was signed.
//!
//! So we require all three indices to be `u16::MAX` — the sentinel meaning
//! "this instruction" — which makes the precompile instruction self-contained
//! and its bytes the same bytes we read. Anything else is rejected.

use anchor_lang::prelude::*;
use solana_instructions_sysvar::{load_current_index_checked, load_instruction_at_checked};

use crate::error::VeilError;

/// Header size before the signature-offsets block.
const SIGNATURE_OFFSETS_START: usize = 2;
/// Size of one `Ed25519SignatureOffsets` record.
const SIGNATURE_OFFSETS_SERIALIZED_SIZE: usize = 14;
/// Where `new_ed25519_instruction` places the public key.
const DATA_START: usize = SIGNATURE_OFFSETS_START + SIGNATURE_OFFSETS_SERIALIZED_SIZE;

const PUBKEY_SERIALIZED_SIZE: usize = 32;
const SIGNATURE_SERIALIZED_SIZE: usize = 64;

/// Sentinel meaning "read this field from the instruction currently executing"
/// — i.e. the precompile instruction itself.
const SELF_INSTRUCTION_INDEX: u16 = u16::MAX;

/// The message we require the seller to have signed: the 32-byte terms hash.
const EXPECTED_MESSAGE_LEN: u16 = 32;

fn read_u16(data: &[u8], at: usize) -> Result<u16> {
    let bytes = data
        .get(at..at + 2)
        .ok_or_else(|| error!(VeilError::SignatureVerificationMalformed))?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

/// Verify that the instruction immediately preceding this one is an Ed25519
/// precompile instruction attesting that `expected_signer` signed
/// `expected_message`.
///
/// **Position is deterministic and relative**: the precompile must sit at
/// `current_index - 1`. A relative position survives being bundled with
/// unrelated instructions (a compute-budget request, an ATA creation) in a way
/// that hardcoding index 0 would not, while still leaving the client no
/// freedom to hide the precompile somewhere the program does not look.
pub fn verify_seller_signature(
    instructions_sysvar: &AccountInfo,
    expected_signer: &Pubkey,
    expected_message: &[u8; 32],
) -> Result<()> {
    // The sysvar account must be the real one. Anchor's `address` constraint
    // pins it in the account struct; this is belt and braces for any caller
    // that reaches this function another way.
    require_keys_eq!(
        *instructions_sysvar.key,
        solana_sdk_ids::sysvar::instructions::ID,
        VeilError::InvalidInstructionsSysvar
    );

    let current_index = load_current_index_checked(instructions_sysvar)
        .map_err(|_| error!(VeilError::MissingSignatureVerification))?;

    // Nothing can precede index 0, so a quote instruction there can never have
    // been preceded by a verification.
    let preceding_index = current_index
        .checked_sub(1)
        .ok_or_else(|| error!(VeilError::MissingSignatureVerification))?;

    let ix = load_instruction_at_checked(preceding_index as usize, instructions_sysvar)
        .map_err(|_| error!(VeilError::MissingSignatureVerification))?;

    // It must be the native precompile, not some program impersonating it.
    require_keys_eq!(
        ix.program_id,
        solana_sdk_ids::ed25519_program::ID,
        VeilError::WrongSignatureVerificationProgram
    );

    let data = &ix.data;

    // Exactly one signature. A multi-signature precompile instruction would
    // leave us checking one record while the transaction proves others we never
    // looked at.
    let num_signatures = *data
        .first()
        .ok_or_else(|| error!(VeilError::SignatureVerificationMalformed))?;
    require!(num_signatures == 1, VeilError::ExpectedExactlyOneSignature);

    let signature_offset = read_u16(data, SIGNATURE_OFFSETS_START)?;
    let signature_instruction_index = read_u16(data, SIGNATURE_OFFSETS_START + 2)?;
    let public_key_offset = read_u16(data, SIGNATURE_OFFSETS_START + 4)?;
    let public_key_instruction_index = read_u16(data, SIGNATURE_OFFSETS_START + 6)?;
    let message_data_offset = read_u16(data, SIGNATURE_OFFSETS_START + 8)?;
    let message_data_size = read_u16(data, SIGNATURE_OFFSETS_START + 10)?;
    let message_instruction_index = read_u16(data, SIGNATURE_OFFSETS_START + 12)?;

    // **The critical check.** All three components must live inside this same
    // precompile instruction, so the bytes we read below are the bytes the
    // runtime actually verified.
    require!(
        signature_instruction_index == SELF_INSTRUCTION_INDEX
            && public_key_instruction_index == SELF_INSTRUCTION_INDEX
            && message_instruction_index == SELF_INSTRUCTION_INDEX,
        VeilError::SignatureNotSelfContained
    );

    // Canonical layout produced by `new_ed25519_instruction`. Pinning the
    // offsets means a hand-rolled instruction cannot overlap the fields in some
    // creative way and have us read a public key out of the message region.
    require!(
        public_key_offset as usize == DATA_START
            && signature_offset as usize == DATA_START + PUBKEY_SERIALIZED_SIZE
            && message_data_offset as usize
                == DATA_START + PUBKEY_SERIALIZED_SIZE + SIGNATURE_SERIALIZED_SIZE,
        VeilError::SignatureVerificationMalformed
    );

    require!(
        message_data_size == EXPECTED_MESSAGE_LEN,
        VeilError::SignatureMessageMismatch
    );

    let signer_bytes = data
        .get(public_key_offset as usize..public_key_offset as usize + PUBKEY_SERIALIZED_SIZE)
        .ok_or_else(|| error!(VeilError::SignatureVerificationMalformed))?;
    require!(
        signer_bytes == expected_signer.as_ref(),
        VeilError::SignatureSignerMismatch
    );

    let message_bytes = data
        .get(
            message_data_offset as usize..message_data_offset as usize + message_data_size as usize,
        )
        .ok_or_else(|| error!(VeilError::SignatureVerificationMalformed))?;
    require!(
        message_bytes == expected_message.as_slice(),
        VeilError::SignatureMessageMismatch
    );

    Ok(())
}
