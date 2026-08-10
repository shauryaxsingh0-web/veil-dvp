use anchor_lang::prelude::*;

use crate::{constants::*, error::VeilError, events::PauseToggled, state::Config};

#[derive(Accounts)]
pub struct SetPaused<'info> {
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,          // INV-11: reuse the stored canonical bump
        // INV-04: only the recorded admin may flip this.
        constraint = config.admin == admin.key() @ VeilError::NotAdmin,
    )]
    pub config: Account<'info, Config>,
}

pub fn handle_set_paused(ctx: Context<SetPaused>, paused: bool) -> Result<()> {
    ctx.accounts.config.paused = paused;

    emit!(PauseToggled {
        admin: ctx.accounts.admin.key(),
        paused,
    });

    msg!("Veil DvP paused = {}", paused);
    Ok(())
}
