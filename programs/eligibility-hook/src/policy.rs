//! Transfer policy: the actual decision logic, kept out of the entrypoint.
//!
//! Everything here is a pure-ish function over account data, so the rules can
//! be read and reviewed without untangling Anchor account plumbing.

use anchor_lang::prelude::*;
use spl_token_2022_interface::{
    extension::{transfer_hook::TransferHookAccount, BaseStateWithExtensions, StateWithExtensions},
    state::Account as TokenAccountState,
};

use crate::{
    constants::*,
    error::HookError,
    state::{Participant, Registry},
};

/// **The non-bypassability check (INV-16).**
///
/// Token-2022 sets the `TransferHookAccount.transferring` flag on the source
/// and destination accounts *only* for the duration of a real transfer, and
/// clears it immediately afterwards. Any other caller — someone invoking this
/// program directly with hand-picked accounts to "prove" a wallet is eligible,
/// or to warm a cache, or to probe the registry — sees the flag as false.
///
/// Without this check the hook is still correct for real transfers, but it
/// becomes a free oracle that anyone can call with arbitrary accounts. The
/// reference implementation in `solana-program/transfer-hook` performs exactly
/// this check on both accounts, and returns `ProgramCalledOutsideOfTransfer`.
pub fn assert_transferring(info: &AccountInfo) -> Result<()> {
    let data = info
        .try_borrow_data()
        .map_err(|_| error!(HookError::InvalidTokenAccount))?;
    let state = StateWithExtensions::<TokenAccountState>::unpack(&data)
        .map_err(|_| error!(HookError::InvalidTokenAccount))?;
    let extension = state
        .get_extension::<TransferHookAccount>()
        .map_err(|_| error!(HookError::ProgramCalledOutsideOfTransfer))?;

    require!(
        bool::from(extension.transferring),
        HookError::ProgramCalledOutsideOfTransfer
    );
    Ok(())
}

/// Read the `owner` and `mint` of a Token-2022 account.
///
/// Eligibility is a property of the **owner**, not of the signing authority.
/// A delegate can be authorised to move someone else's tokens; if we checked
/// the authority instead, an approved delegate could drain an unapproved
/// wallet, or an unapproved delegate could be blocked from moving an approved
/// wallet's tokens. Neither is the policy we want.
pub fn read_token_account(info: &AccountInfo) -> Result<(Pubkey, Pubkey)> {
    let data = info
        .try_borrow_data()
        .map_err(|_| error!(HookError::InvalidTokenAccount))?;
    let state = StateWithExtensions::<TokenAccountState>::unpack(&data)
        .map_err(|_| error!(HookError::InvalidTokenAccount))?;
    Ok((state.base.owner, state.base.mint))
}

/// Is this token account a settlement escrow vault controlled by its own owner?
///
/// The predicate is `token_account == PDA(["vault", owner, mint], settlement)`.
///
/// **Why this is safe, and why it is not a blanket whitelist.** The settlement
/// program can only sign for PDAs of itself. Its escrow vaults are derived as
/// `["vault", quote, mint]` where `quote` is the vault's token-account owner.
/// So the set of accounts matching this predicate is exactly the set of vaults
/// that program can actually operate — no more. Crucially, the exemption is
/// **one-sided**: the counterparty on the other end of the transfer still has
/// to be an approved participant, so an escrow can never deliver a bond to an
/// unauthorised wallet.
///
/// The alternative — trusting "the caller is the settlement program" — would
/// have let that program send bonds anywhere, which is precisely the blanket
/// permission we are avoiding.
pub fn is_settlement_vault(
    token_account: &Pubkey,
    owner: &Pubkey,
    mint: &Pubkey,
    settlement_program: &Pubkey,
) -> bool {
    if *settlement_program == Pubkey::default() {
        return false;
    }
    let (expected, _bump) = Pubkey::find_program_address(
        &[SETTLEMENT_VAULT_SEED, owner.as_ref(), mint.as_ref()],
        settlement_program,
    );
    expected == *token_account
}

/// Load and validate a `Participant` record supplied as a raw account.
///
/// The record may legitimately not exist — an unregistered wallet has no
/// account at the derived address — so this cannot be an `Account<'info, T>`
/// in the `Accounts` struct. Every check Anchor would have done is therefore
/// done by hand:
///
/// 1. the address is the canonical PDA for `(registry, owner)` — a spoofed
///    account at a different address is rejected (INV-17);
/// 2. the account is owned by **this** program — an attacker cannot hand us a
///    look-alike account they created under a program they control;
/// 3. the 8-byte Anchor discriminator matches `Participant` — no type
///    confusion with a `Registry` of a compatible size;
/// 4. the stored `registry` and `owner` fields match what we derived — defence
///    in depth against a future seed change.
pub fn load_participant(
    info: &AccountInfo,
    registry_key: &Pubkey,
    owner: &Pubkey,
    hook_program_id: &Pubkey,
) -> Result<Participant> {
    let (expected, _bump) = Pubkey::find_program_address(
        &[PARTICIPANT_SEED, registry_key.as_ref(), owner.as_ref()],
        hook_program_id,
    );
    require_keys_eq!(*info.key, expected, HookError::ParticipantMismatch);

    // A never-created PDA is owned by the system program and has no data.
    require_keys_eq!(
        *info.owner,
        *hook_program_id,
        HookError::ParticipantNotRegistered
    );

    let data = info
        .try_borrow_data()
        .map_err(|_| error!(HookError::ParticipantNotRegistered))?;
    let mut slice: &[u8] = &data;
    let participant = Participant::try_deserialize(&mut slice)
        .map_err(|_| error!(HookError::ParticipantNotRegistered))?;

    require_keys_eq!(
        participant.registry,
        *registry_key,
        HookError::ParticipantMismatch
    );
    require_keys_eq!(participant.owner, *owner, HookError::ParticipantMismatch);
    require!(
        participant.version == PARTICIPANT_SCHEMA_VERSION,
        HookError::UnsupportedSchemaVersion
    );

    Ok(participant)
}

/// Which end of the transfer is being authorised. Only used for error
/// attribution, so a failing test says *which* side was unauthorised.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Source,
    Destination,
}

/// Authorise one end of a transfer.
///
/// Order matters: the escrow predicate is checked first and short-circuits,
/// because a vault will never have a participant record.
#[allow(clippy::too_many_arguments)]
pub fn authorize_side(
    side: Side,
    token_account: &AccountInfo,
    participant_info: &AccountInfo,
    registry: &Registry,
    registry_key: &Pubkey,
    mint: &Pubkey,
    hook_program_id: &Pubkey,
    now: i64,
) -> Result<()> {
    let (owner, account_mint) = read_token_account(token_account)?;

    // The token account must belong to the mint being transferred. Token-2022
    // enforces this too; re-checking costs nothing and means this function is
    // safe to reason about in isolation.
    require_keys_eq!(account_mint, *mint, HookError::TokenAccountMintMismatch);

    // Escrow: structurally recognised, no registry entry needed.
    if is_settlement_vault(
        token_account.key,
        &owner,
        mint,
        &registry.settlement_program,
    ) {
        return Ok(());
    }

    let participant = load_participant(participant_info, registry_key, &owner, hook_program_id)?;

    if !participant.is_eligible_at(now) {
        return Err(match side {
            Side::Source => error!(HookError::SourceNotAuthorized),
            Side::Destination => error!(HookError::DestinationNotAuthorized),
        });
    }

    Ok(())
}
