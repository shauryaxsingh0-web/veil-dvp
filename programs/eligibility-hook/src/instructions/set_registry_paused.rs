use anchor_lang::prelude::*;

use crate::{constants::*, error::HookError, events::RegistryPauseToggled, state::Registry};

/// Freeze or unfreeze **all** transfers of the bond mint.
///
/// This exists because the hook checks `registry.paused` on every transfer, and
/// a check nothing can ever trigger is dead code pretending to be a control.
/// A transfer agent halting trading in a security is also a real-world
/// operation, not an invented one.
#[derive(Accounts)]
pub struct SetRegistryPaused<'info> {
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [REGISTRY_SEED, registry.mint.as_ref()],
        bump = registry.bump,                                       // INV-11
        constraint = registry.admin == admin.key() @ HookError::NotRegistryAdmin, // INV-04
    )]
    pub registry: Account<'info, Registry>,
}

pub fn handle_set_registry_paused(ctx: Context<SetRegistryPaused>, paused: bool) -> Result<()> {
    ctx.accounts.registry.paused = paused;

    emit!(RegistryPauseToggled {
        registry: ctx.accounts.registry.key(),
        admin: ctx.accounts.admin.key(),
        paused,
    });

    msg!("Bond transfers paused = {}", paused);
    Ok(())
}
