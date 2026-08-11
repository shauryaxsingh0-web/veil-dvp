//! Minimal CPI passthrough — an isolated feasibility spike, not a Veil program.
//!
//! ## What it answers
//!
//! Whether a program can invoke the Token-2022 **confidential transfer**
//! (consuming pre-verified proof-context accounts) by CPI, using a PDA it
//! controls as the source authority — i.e. whether Veil's escrow-vault custody
//! model (`INV-14: no hidden custody`) is compatible with a confidential cash
//! leg, or whether a delegate would be required.
//!
//! ## What it does
//!
//! Forwards one inner instruction verbatim, signing for exactly one PDA.
//!
//! ```text
//! instruction data : [vault_index: u8][bump: u8][inner instruction data ...]
//! accounts         : [0] inner program
//!                    [1] mint          (PDA seed)
//!                    [2..] inner instruction accounts, in order
//! ```
//!
//! `vault_index` is an index into the inner account list. That account is
//! re-marked `is_signer` in the constructed inner instruction and signed for
//! with `invoke_signed` using seeds `["veil-vault", mint]`. Every other account
//! keeps the flags the caller supplied.
//!
//! It moves no tokens of its own and holds no authority beyond the PDA it
//! derives. It is not deployed anywhere but a local test validator.

use solana_account_info::AccountInfo;
use solana_address::Address;
use solana_cpi::invoke_signed;
use solana_instruction::{AccountMeta, Instruction};
use solana_program_error::{ProgramError, ProgramResult};

pub const VAULT_SEED: &[u8] = b"veil-vault";

solana_program_entrypoint::entrypoint!(process_instruction);

pub fn process_instruction(
    _program_id: &Address,
    accounts: &[AccountInfo],
    data: &[u8],
) -> ProgramResult {
    if data.len() < 2 {
        return Err(ProgramError::InvalidInstructionData);
    }
    let vault_index = data[0] as usize;
    let bump = data[1];
    let inner_data = &data[2..];

    if accounts.len() < 3 {
        return Err(ProgramError::NotEnoughAccountKeys);
    }
    let inner_program = &accounts[0];
    let mint = &accounts[1];
    let inner_accounts = &accounts[2..];

    if vault_index >= inner_accounts.len() {
        return Err(ProgramError::InvalidInstructionData);
    }
    let vault = inner_accounts[vault_index].key;

    let metas: Vec<AccountMeta> = inner_accounts
        .iter()
        .enumerate()
        .map(|(i, a)| AccountMeta {
            pubkey: *a.key,
            // The PDA cannot be a transaction signer; it becomes one here, and
            // only here, via `invoke_signed`.
            is_signer: a.is_signer || i == vault_index,
            is_writable: a.is_writable,
        })
        .collect();

    let ix = Instruction {
        program_id: *inner_program.key,
        accounts: metas,
        data: inner_data.to_vec(),
    };

    let mut infos: Vec<AccountInfo> = inner_accounts.to_vec();
    infos.push(inner_program.clone());

    solana_msg::msg!("m4-cpi-spike: forwarding to inner program, signing for vault");
    invoke_signed(&ix, &infos, &[&[VAULT_SEED, mint.key.as_ref(), &[bump]]])?;
    let _ = vault;
    Ok(())
}
