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

pub fn handle_initialize_registry(ctx: Context<InitializeRegistry>) -> Result<()> {
    let registry = &mut ctx.accounts.registry;

    registry.version = REGISTRY_SCHEMA_VERSION;
    registry.mint = ctx.accounts.mint.key();
    registry.admin = ctx.accounts.admin.key();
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
