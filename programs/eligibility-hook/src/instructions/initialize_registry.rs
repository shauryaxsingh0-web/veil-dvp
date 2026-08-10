use anchor_lang::prelude::*;
use anchor_spl::token_interface::Mint;

use crate::{constants::*, events::RegistryInitialized, state::Registry};

#[derive(Accounts)]
pub struct InitializeRegistry<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    /// The restricted mint this registry governs.
    ///
    /// `InterfaceAccount<Mint>` deserializes and validates the account as a
    /// real Token-2022 (or SPL Token) mint. Passing an arbitrary account here
    /// fails at deserialization, so the registry can never be anchored to
    /// something that is not a mint (INV-08).
    pub mint: InterfaceAccount<'info, Mint>,

    #[account(
        init,
        payer = admin,
        space = Registry::SPACE,
        seeds = [REGISTRY_SEED, mint.key().as_ref()],
        bump
    )]
    pub registry: Account<'info, Registry>,

    pub system_program: Program<'info, System>,
}

/// `settlement_program` is the program whose escrow vaults this registry will
/// recognise. Pass `Pubkey::default()` to disable escrow recognition entirely,
/// which makes the policy a pure wallet-to-wallet allowlist.
///
/// It is set at initialization and immutable. Making it mutable would let a
/// compromised admin point it at an attacker program whose "vaults" could then
/// launder bonds past the allowlist.
pub fn handle_initialize_registry(
    ctx: Context<InitializeRegistry>,
    settlement_program: Pubkey,
) -> Result<()> {
    let registry = &mut ctx.accounts.registry;

    registry.version = REGISTRY_SCHEMA_VERSION;
    registry.mint = ctx.accounts.mint.key();
    registry.admin = ctx.accounts.admin.key();
    registry.settlement_program = settlement_program;
    registry.paused = false;
    registry.approved_count = 0;
    registry.revoked_count = 0;
    registry.bump = ctx.bumps.registry; // INV-11

    emit!(RegistryInitialized {
        registry: registry.key(),
        mint: registry.mint,
        admin: registry.admin,
    });

    msg!("Eligibility registry initialised (DEMO — not KYC)");
    Ok(())
}
