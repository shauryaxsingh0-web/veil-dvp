//! Test support for the offchain seller-signed RFQ (M3).
//!
//! The Ed25519 precompile instruction is built **by hand** rather than with a
//! helper, because most of the adversarial suite consists of instructions that
//! are deliberately not canonical — a signature whose message is pulled from
//! another instruction, two signatures where one is expected, shifted offsets.
//! A builder that only emits valid instructions could not express those.

use anchor_lang::{
    prelude::Pubkey,
    solana_program::instruction::{AccountMeta, Instruction},
    system_program, InstructionData, ToAccountMetas,
};
use solana_keypair::Keypair;
use solana_signer::Signer;

use veil_settlement::state::{compute_terms_hash, SettlementMode, TermsInput};

use crate::{
    dvp::{config_pda, quote_pda, vault_pda},
    token_2022_id, TEST_CLUSTER_DOMAIN,
};

/// Byte layout of the Ed25519 precompile instruction. Fixed by the runtime.
pub const SIGNATURE_OFFSETS_START: usize = 2;
pub const DATA_START: usize = 16;
pub const PUBKEY_LEN: usize = 32;
pub const SIGNATURE_LEN: usize = 64;
/// The sentinel meaning "this instruction".
pub const SELF_IX: u16 = u16::MAX;

/// As [`terms_hash`], but with the program id also variable, so a test can
/// prove a quote signed for a *different deployment* is rejected.
#[allow(clippy::too_many_arguments)]
pub fn terms_hash_for_program(
    program_id: &Pubkey,
    quote_id: &[u8; 32],
    seller: &Pubkey,
    buyer: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
    bond_amount: u64,
    cash_amount: u64,
    expiry: i64,
    cluster_domain: &[u8; 32],
) -> [u8; 32] {
    compute_terms_hash(&TermsInput {
        program_id,
        cluster_domain,
        quote_id,
        seller,
        buyer,
        bond_mint,
        cash_mint,
        bond_amount,
        cash_amount,
        cash_commitment: &[0u8; 64],
        expiry,
        settlement_mode: SettlementMode::Public,
    })
}

/// The terms hash the program will compute, reproduced client-side.
///
/// Calls the program's own `compute_terms_hash`, so the two can never disagree
/// about the preimage — the point of the exercise is the *signature*, not
/// re-implementing the hash.
#[allow(clippy::too_many_arguments)]
pub fn terms_hash(
    quote_id: &[u8; 32],
    seller: &Pubkey,
    buyer: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
    bond_amount: u64,
    cash_amount: u64,
    expiry: i64,
    cluster_domain: &[u8; 32],
) -> [u8; 32] {
    compute_terms_hash(&TermsInput {
        program_id: &veil_settlement::ID,
        cluster_domain,
        quote_id,
        seller,
        buyer,
        bond_mint,
        cash_mint,
        bond_amount,
        cash_amount,
        cash_commitment: &[0u8; 64],
        expiry,
        settlement_mode: SettlementMode::Public,
    })
}

/// Every knob of the precompile instruction, so tests can bend any one of them.
pub struct Ed25519Parts {
    pub num_signatures: u8,
    pub signature_offset: u16,
    pub signature_instruction_index: u16,
    pub public_key_offset: u16,
    pub public_key_instruction_index: u16,
    pub message_data_offset: u16,
    pub message_data_size: u16,
    pub message_instruction_index: u16,
    pub public_key: [u8; 32],
    pub signature: [u8; 64],
    pub message: Vec<u8>,
}

impl Ed25519Parts {
    /// The canonical instruction the runtime's own builder would produce.
    pub fn canonical(signer: &Keypair, message: &[u8]) -> Self {
        let sig = signer.sign_message(message);
        let mut signature = [0u8; 64];
        signature.copy_from_slice(sig.as_ref());

        Self {
            num_signatures: 1,
            public_key_offset: DATA_START as u16,
            public_key_instruction_index: SELF_IX,
            signature_offset: (DATA_START + PUBKEY_LEN) as u16,
            signature_instruction_index: SELF_IX,
            message_data_offset: (DATA_START + PUBKEY_LEN + SIGNATURE_LEN) as u16,
            message_data_size: message.len() as u16,
            message_instruction_index: SELF_IX,
            public_key: signer.pubkey().to_bytes(),
            signature,
            message: message.to_vec(),
        }
    }

    pub fn build(&self) -> Instruction {
        let mut data =
            Vec::with_capacity(DATA_START + PUBKEY_LEN + SIGNATURE_LEN + self.message.len());
        data.push(self.num_signatures);
        data.push(0); // padding
        data.extend_from_slice(&self.signature_offset.to_le_bytes());
        data.extend_from_slice(&self.signature_instruction_index.to_le_bytes());
        data.extend_from_slice(&self.public_key_offset.to_le_bytes());
        data.extend_from_slice(&self.public_key_instruction_index.to_le_bytes());
        data.extend_from_slice(&self.message_data_offset.to_le_bytes());
        data.extend_from_slice(&self.message_data_size.to_le_bytes());
        data.extend_from_slice(&self.message_instruction_index.to_le_bytes());
        debug_assert_eq!(data.len(), DATA_START);
        data.extend_from_slice(&self.public_key);
        data.extend_from_slice(&self.signature);
        data.extend_from_slice(&self.message);

        Instruction {
            program_id: solana_sdk_ids::ed25519_program::ID,
            accounts: vec![],
            data,
        }
    }
}

/// The canonical Ed25519 verification instruction for `signer` over `message`.
pub fn ed25519_verify_ix(signer: &Keypair, message: &[u8]) -> Instruction {
    Ed25519Parts::canonical(signer, message).build()
}

#[allow(clippy::too_many_arguments)]
pub fn create_quote_signed_ix(
    seller: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
    seller_bond_account: &Pubkey,
    quote_id: [u8; 32],
    buyer: Pubkey,
    bond_amount: u64,
    cash_amount: u64,
    expiry: i64,
    extras: Vec<AccountMeta>,
) -> Instruction {
    let quote = quote_pda(seller, &quote_id);
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::CreateQuoteSigned {
            quote_id,
            buyer,
            bond_amount,
            cash_amount,
            expiry,
            settlement_mode: SettlementMode::Public,
        }
        .data(),
        veil_settlement::accounts::CreateQuoteSigned {
            seller: *seller,
            config: config_pda(),
            bond_mint: *bond_mint,
            cash_mint: *cash_mint,
            quote,
            seller_bond_account: *seller_bond_account,
            bond_vault: vault_pda(&quote, bond_mint),
            instructions_sysvar: solana_sdk_ids::sysvar::instructions::ID,
            token_program: token_2022_id(),
            system_program: system_program::ID,
        }
        .to_account_metas(None)
        .into_iter()
        .chain(extras)
        .collect::<Vec<_>>(),
    )
}

/// The demo domain, re-exported so tests can build a hash for the *wrong* one.
pub const DOMAIN: [u8; 32] = TEST_CLUSTER_DOMAIN;
