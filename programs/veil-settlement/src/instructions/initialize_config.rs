use anchor_lang::prelude::*;

use crate::{constants::*, events::ConfigInitialized, state::Config};

#[derive(Accounts)]
pub struct InitializeConfig<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        init,
        payer = admin,
        space = Config::SPACE,
        seeds = [CONFIG_SEED],
        bump
    )]
    pub config: Account<'info, Config>,

    pub system_program: Program<'info, System>,
}

/// Create the singleton protocol config.
///
/// `cluster_domain` is supplied by the client and should be the first 32 bytes
/// of the cluster genesis hash. A program cannot read the genesis hash itself,
/// so this is necessarily trusted input — but it is written **once** and is
/// immutable afterwards, and `scripts/verify-deployment.ts` checks the on-chain
/// value against the real genesis hash of the cluster it connects to. The
/// failure mode of a wrong value is "offchain quote signatures are bound to the
/// wrong domain", which the verification script catches, not "funds move".
pub fn handle_initialize_config(
    ctx: Context<InitializeConfig>,
    cluster_domain: [u8; 32],
) -> Result<()> {
    let config = &mut ctx.accounts.config;

    config.version = CONFIG_SCHEMA_VERSION;
    config.admin = ctx.accounts.admin.key();
    config.cluster_domain = cluster_domain;
    config.paused = false;
    config.quotes_created = 0;
    config.quotes_settled = 0;
    config.quotes_cancelled = 0;
    // INV-11: store the canonical bump found by Anchor; never accept one from
    // the caller and never recompute it later.
    config.bump = ctx.bumps.config;

    emit!(ConfigInitialized {
        admin: config.admin,
        cluster_domain,
        version: config.version,
    });

    msg!("Veil DvP config initialised (DEMO — mock assets only)");
    Ok(())
}
