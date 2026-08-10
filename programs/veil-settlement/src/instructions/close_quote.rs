use anchor_lang::prelude::*;

use crate::{
    constants::*,
    error::VeilError,
    events::QuoteClosed,
    state::{Config, Quote},
};

/// Close a finished quote and return its rent to the seller.
///
/// Refuses while either escrow vault still exists. That ordering is the whole
/// safety property: closing the quote destroys the `Quote` PDA, and the vaults'
/// authority *is* that PDA. Close it first and the vaults become permanently
/// unspendable — nothing could ever sign for them again.
///
/// So the only route to closure is: empty and close both vaults
/// (`reclaim_escrow`, or `quarantine_escrow` when compliance blocks the
/// refund), then close the quote.
#[derive(Accounts)]
pub struct CloseQuote<'info> {
    /// The seller paid the quote's rent at `create_quote` and gets it back.
    #[account(mut)]
    pub seller: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    #[account(
        mut,
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                          // INV-11
        constraint = quote.seller == seller.key() @ VeilError::NotSeller, // INV-04
        close = seller,
    )]
    pub quote: Account<'info, Quote>,

    /// CHECK: must **not** exist. Address is pinned by the seeds constraint, and
    /// the handler asserts the account is gone. Typed as `UncheckedAccount`
    /// precisely because a closed account cannot be deserialized.
    #[account(
        seeds = [VAULT_SEED, quote.key().as_ref(), quote.bond_mint.as_ref()],
        bump,
    )]
    pub bond_vault: UncheckedAccount<'info>,

    /// CHECK: see `bond_vault`. May never have existed at all — a quote
    /// cancelled before acceptance has no cash vault.
    #[account(
        seeds = [VAULT_SEED, quote.key().as_ref(), quote.cash_mint.as_ref()],
        bump,
    )]
    pub cash_vault: UncheckedAccount<'info>,
}

/// A closed (or never-created) account has no data and no lamports.
fn assert_closed(info: &AccountInfo, label: &str) -> Result<()> {
    if !info.data_is_empty() || info.lamports() > 0 {
        msg!("{} is still open; reclaim or quarantine it first", label);
        return Err(error!(VeilError::VaultStillOpen));
    }
    Ok(())
}

pub fn handle_close_quote(ctx: Context<CloseQuote>) -> Result<()> {
    let quote = &ctx.accounts.quote;

    require!(quote.status.is_terminal(), VeilError::QuoteNotTerminal);

    assert_closed(&ctx.accounts.bond_vault, "bond vault")?;
    assert_closed(&ctx.accounts.cash_vault, "cash vault")?;

    emit!(QuoteClosed {
        quote: quote.key(),
        seller: quote.seller,
    });

    Ok(())
}
