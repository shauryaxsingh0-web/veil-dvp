//! Does the workspace's Token-2022 crate encode the confidential `Transfer`
//! the same way the version already proven against devnet does?
//!
//! `settle_confidential` has to build this instruction **on chain**, using the
//! workspace family (`spl-token-2022-interface 2.1.0`, `solana-zk-sdk 4.0.0`).
//! The instruction that was actually accepted by devnet's Token-2022 in
//! `scripts/run-m4-cpi-spike.sh` was built with `3.0.0` / `7.0.1`.
//!
//! If those two encoders disagree by even one byte, the on-chain path is dead
//! and no amount of testing further up would reveal it clearly. So the bytes are
//! pinned here against a golden vector captured from the 3.0.0 build
//! (`tools/m4-context-probe`, `--emit-golden-transfer`), for fixed inputs.

use anchor_lang::solana_program::pubkey::Pubkey;
use solana_zk_sdk::encryption::pod::{
    auth_encryption::PodAeCiphertext, elgamal::PodElGamalCiphertext,
};
use spl_token_2022_interface::extension::confidential_transfer::instruction as ct;
use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;

/// Deterministic stand-ins. Nothing secret: these are public byte patterns.
fn fixture() -> (Pubkey, Pubkey, Pubkey, Pubkey, Pubkey, Pubkey, Pubkey) {
    (
        Pubkey::new_from_array([1u8; 32]), // source
        Pubkey::new_from_array([2u8; 32]), // mint
        Pubkey::new_from_array([3u8; 32]), // destination
        Pubkey::new_from_array([4u8; 32]), // authority
        Pubkey::new_from_array([5u8; 32]), // equality context
        Pubkey::new_from_array([6u8; 32]), // validity context
        Pubkey::new_from_array([7u8; 32]), // range context
    )
}

fn build() -> anchor_lang::solana_program::instruction::Instruction {
    let (source, mint, dest, authority, eq, val, range) = fixture();
    // Fixed, non-secret byte patterns so the vector is reproducible. The pod
    // types keep their inner array private, so they are built by `bytemuck`
    // cast — the same reinterpretation the on-chain program will do when it
    // reads these fields out of instruction data.
    let decryptable: PodAeCiphertext = bytemuck::cast([0xA1u8; 36]);
    let ct_lo: PodElGamalCiphertext = bytemuck::cast([0xB2u8; 64]);
    let ct_hi: PodElGamalCiphertext = bytemuck::cast([0xC3u8; 64]);
    ct::inner_transfer(
        &spl_token_2022_interface::id(),
        &source,
        &mint,
        &dest,
        &decryptable,
        &ct_lo,
        &ct_hi,
        &authority,
        &[],
        ProofLocation::ContextStateAccount(&eq),
        ProofLocation::ContextStateAccount(&val),
        ProofLocation::ContextStateAccount(&range),
    )
    .expect("build inner_transfer")
}

/// Captured from `cargo run --bin m4-golden-transfer` in
/// `tools/m4-context-probe`, which builds the same instruction with
/// `spl-token-2022-interface 3.0.0` / `solana-zk-sdk 7.0.1` — the family whose
/// output devnet's Token-2022 actually accepted in the CPI spike.
const GOLDEN_DATA: &str = "1b07\
a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1\
b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2\
b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2\
c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3\
c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3\
000000";

/// The account list the same golden run produced, as
/// `(index, is_writable, is_signer)`.
const GOLDEN_ACCOUNTS: [(usize, bool, bool); 7] = [
    (0, true, false),  // source token account
    (1, false, false), // mint
    (2, true, false),  // destination token account
    (3, false, false), // equality proof context
    (4, false, false), // ciphertext validity proof context
    (5, false, false), // range proof context
    (6, false, true),  // authority — the ONLY signer
];

#[test]
fn encodes_the_same_bytes_as_the_version_proven_against_devnet() {
    let ix = build();
    let hex: String = ix.data.iter().map(|b| format!("{b:02x}")).collect();

    assert_eq!(ix.program_id, spl_token_2022_interface::id());
    assert_eq!(ix.accounts.len(), GOLDEN_ACCOUNTS.len(), "account count");
    for (i, w, s) in GOLDEN_ACCOUNTS {
        assert_eq!(ix.accounts[i].is_writable, w, "account {i} writability");
        assert_eq!(ix.accounts[i].is_signer, s, "account {i} signer flag");
    }
    assert_eq!(ix.data.len(), 169, "instruction data length");
    assert_eq!(hex, GOLDEN_DATA, "instruction data bytes");

    // Spot-check the two discriminator bytes so a failure above is readable:
    // TokenInstruction::ConfidentialTransferExtension (0x1b) then
    // ConfidentialTransferInstruction::Transfer (0x07).
    assert_eq!(&ix.data[..2], &[0x1b, 0x07]);
    // Three trailing i8 proof-instruction offsets, all zero because every proof
    // lives in a context state account rather than at an instruction offset.
    assert_eq!(&ix.data[166..], &[0, 0, 0]);
}

/// The authority is the only signer, and no proof context is writable. This is
/// what lets a program-signed PDA authorise the transfer without any account
/// being mutated behind the caller's back.
#[test]
fn only_the_authority_signs_and_no_context_is_writable() {
    let ix = build();
    let signers: Vec<_> = ix.accounts.iter().filter(|m| m.is_signer).collect();
    assert_eq!(signers.len(), 1, "exactly one signer");
    let (_, _, _, authority, _, _, _) = fixture();
    assert_eq!(signers[0].pubkey, authority);
    for i in 3..6 {
        assert!(!ix.accounts[i].is_writable, "proof context {i} is writable");
        assert!(!ix.accounts[i].is_signer, "proof context {i} signs");
    }
}
