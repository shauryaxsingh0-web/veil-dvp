//! The transfer-hook entrypoint that Token-2022 calls on every transfer of the
//! bond mint.
//!
//! ## Account order is not ours to choose
//!
//! Token-2022 always passes these five first, positionally:
//!
//! ```text
//! 0 source token account
//! 1 mint
//! 2 destination token account
//! 3 source authority (owner OR delegate)
//! 4 extra account meta list (validation account)
//! ```
//!
//! then whatever the ELAM recipe resolved to. The `Accounts` struct below must
//! match that order exactly.
//!
//! ## What this entrypoint actually decides
//!
//! Nothing. It sequences checks and delegates every decision to
//! [`crate::policy`]. That separation is deliberate: the policy is the part a
//! reviewer needs to read closely, and it should not be tangled up with
//! account plumbing.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::Mint;
use spl_discriminator::SplDiscriminate;
use spl_tlv_account_resolution::state::ExtraAccountMetaList;
use spl_transfer_hook_interface::{
    get_extra_account_metas_address, instruction::ExecuteInstruction,
};

use crate::{
    constants::*,
    error::HookError,
    policy::{self, Side},
    state::Registry,
};

#[derive(Accounts)]
pub struct Execute<'info> {
    /// CHECK: Token-2022 source token account. Not an `InterfaceAccount` on
    /// purpose — mid-transfer it must be read with the extension-aware unpacker
    /// so the `transferring` flag can be inspected. Validated in `policy`.
    pub source_token: UncheckedAccount<'info>,

    pub mint: InterfaceAccount<'info, Mint>,

    /// CHECK: Token-2022 destination token account. See `source_token`.
    pub destination_token: UncheckedAccount<'info>,

    /// CHECK: the source authority. Deliberately unchecked and deliberately
    /// **unused** in the policy decision — it may be a delegate rather than the
    /// owner, and eligibility is a property of the owner. Token-2022 has
    /// already verified this account signed for the transfer; re-deriving any
    /// meaning from it here would be duplicating the token program's job.
    pub authority: UncheckedAccount<'info>,

    /// CHECK: address is verified against `get_extra_account_metas_address`
    /// below, and its contents are parsed as SPL TLV rather than Anchor data.
    pub extra_account_meta_list: UncheckedAccount<'info>,

    /// Policy state for this mint. Anchor validates the PDA, the owning
    /// program and the discriminator; the `check_account_infos` call below
    /// independently proves it is the account the ELAM recipe resolves to.
    #[account(
        seeds = [REGISTRY_SEED, mint.key().as_ref()],
        bump = registry.bump,                                       // INV-11
    )]
    pub registry: Account<'info, Registry>,

    /// CHECK: may legitimately not exist — an unregistered wallet has no
    /// account at the derived address. Fully validated by
    /// `policy::load_participant` (INV-17).
    pub source_participant: UncheckedAccount<'info>,

    /// CHECK: see `source_participant`.
    pub destination_participant: UncheckedAccount<'info>,
}

pub fn handle_execute(ctx: Context<Execute>, amount: u64) -> Result<()> {
    let mint_key = ctx.accounts.mint.key();
    let registry_key = ctx.accounts.registry.key();

    // ---- 1. The validation account must be the canonical one -------------
    //
    // Checked before anything else: every other guarantee in this function is
    // derived from the recipe stored in this account, so if it is the wrong
    // account nothing below means anything.
    let expected_validation = get_extra_account_metas_address(&mint_key, &crate::ID);
    require_keys_eq!(
        ctx.accounts.extra_account_meta_list.key(),
        expected_validation,
        HookError::InvalidValidationAccount
    );

    // ---- 2. Non-bypassability (INV-16) -----------------------------------
    //
    // Both token accounts must be flagged `transferring`, which Token-2022 only
    // does for the duration of a real transfer. This is what stops the hook
    // being called directly as a free eligibility oracle with hand-picked
    // accounts.
    policy::assert_transferring(&ctx.accounts.source_token)?;
    policy::assert_transferring(&ctx.accounts.destination_token)?;

    // ---- 3. The extra accounts are the ones the recipe demands (INV-17) ---
    //
    // This is the anti-spoofing check. Anchor's `seeds` constraint already
    // pins the registry, but the participant accounts are `UncheckedAccount`s
    // and could otherwise be any account at all. `check_account_infos`
    // re-resolves every entry in the ELAM — including the PDAs derived from
    // the token accounts' owner fields — and requires an exact positional
    // match with what was supplied.
    let account_infos = [
        ctx.accounts.source_token.to_account_info(),
        ctx.accounts.mint.to_account_info(),
        ctx.accounts.destination_token.to_account_info(),
        ctx.accounts.authority.to_account_info(),
        ctx.accounts.extra_account_meta_list.to_account_info(),
        ctx.accounts.registry.to_account_info(),
        ctx.accounts.source_participant.to_account_info(),
        ctx.accounts.destination_participant.to_account_info(),
    ];

    // Reconstruct the wire-format instruction data. `Seed::InstructionData`
    // recipes resolve against these bytes, so they must match what Token-2022
    // actually sent, not merely be well-formed.
    let mut instruction_data = Vec::with_capacity(16);
    instruction_data.extend_from_slice(ExecuteInstruction::SPL_DISCRIMINATOR_SLICE);
    instruction_data.extend_from_slice(&amount.to_le_bytes());

    {
        let validation_data = ctx.accounts.extra_account_meta_list.try_borrow_data()?;
        ExtraAccountMetaList::check_account_infos::<ExecuteInstruction>(
            &account_infos,
            &instruction_data,
            &crate::ID,
            &validation_data,
        )
        .map_err(|_| error!(HookError::ExtraAccountResolutionFailed))?;
    }

    // ---- 4. Registry sanity ----------------------------------------------
    let registry = &ctx.accounts.registry;
    require_keys_eq!(registry.mint, mint_key, HookError::MintMismatch);
    require!(
        registry.version == REGISTRY_SCHEMA_VERSION,
        HookError::UnsupportedSchemaVersion
    );
    require!(!registry.paused, HookError::RegistryPaused);

    // ---- 5. The policy decision (INV-05) ---------------------------------
    let now = Clock::get()?.unix_timestamp;

    policy::authorize_side(
        Side::Source,
        &ctx.accounts.source_token,
        &ctx.accounts.source_participant,
        registry,
        &registry_key,
        &mint_key,
        &crate::ID,
        now,
    )?;

    policy::authorize_side(
        Side::Destination,
        &ctx.accounts.destination_token,
        &ctx.accounts.destination_participant,
        registry,
        &registry_key,
        &mint_key,
        &crate::ID,
        now,
    )?;

    Ok(())
}
