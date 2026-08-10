use anchor_lang::prelude::*;
use anchor_spl::token_interface::{
    self, CloseAccount, Mint, TokenAccount, TokenInterface, TransferChecked,
};

use crate::{
    constants::*,
    error::VeilError,
    events::QuoteCancelled,
    math,
    state::{Config, Quote, QuoteStatus},
};

#[derive(Accounts)]
pub struct CancelQuote<'info> {
    #[account(mut)]
    pub seller: Signer<'info>,

    #[account(mut, seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Account<'info, Config>,

    /// Only a quote that has **not** been accepted may be cancelled unilaterally.
    ///
    /// Once the buyer has accepted, their cash is in escrow too, and letting the
    /// seller walk away at will would make acceptance meaningless. An accepted
    /// quote unwinds through expiry instead.
    #[account(
        mut,
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                          // INV-11
        constraint = quote.status == QuoteStatus::Created @ VeilError::InvalidQuoteStatus,
        constraint = quote.seller == seller.key() @ VeilError::NotSeller, // INV-04
    )]
    pub quote: Account<'info, Quote>,

    #[account(constraint = bond_mint.key() == quote.bond_mint @ VeilError::MintMismatch)]
    pub bond_mint: InterfaceAccount<'info, Mint>,

    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), bond_mint.key().as_ref()],
        bump,
    )]
    pub bond_vault: InterfaceAccount<'info, TokenAccount>,

    /// INV-09: the refund can only go back to an account the seller owns.
    #[account(
        mut,
        constraint = seller_bond_account.mint == quote.bond_mint @ VeilError::MintMismatch,
        constraint = seller_bond_account.owner == quote.seller
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub seller_bond_account: InterfaceAccount<'info, TokenAccount>,

    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handle_cancel_quote(ctx: Context<CancelQuote>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;

    let quote = &ctx.accounts.quote;
    let seller = quote.seller;
    let quote_id = quote.quote_id;
    let bump = quote.bump;
    let quote_key = quote.key();

    // Refund whatever is actually sitting in the vault rather than the quoted
    // amount. They should be equal; using the observed balance means a
    // discrepancy leaves nothing stranded (INV-02, INV-14).
    let refund = ctx.accounts.bond_vault.amount;

    let signer_seeds: &[&[&[u8]]] = &[&[QUOTE_SEED, seller.as_ref(), quote_id.as_ref(), &[bump]]];

    if refund > 0 {
        token_interface::transfer_checked(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.key(),
                TransferChecked {
                    from: ctx.accounts.bond_vault.to_account_info(),
                    mint: ctx.accounts.bond_mint.to_account_info(),
                    to: ctx.accounts.seller_bond_account.to_account_info(),
                    authority: ctx.accounts.quote.to_account_info(),
                },
                signer_seeds,
            ),
            refund,
            ctx.accounts.bond_mint.decimals,
        )?;
    }

    // INV-14: close the emptied vault and return its rent. A settlement system
    // must not leave program-owned token accounts lying around after a trade
    // has unwound — that is exactly the "hidden custody" the invariant forbids.
    token_interface::close_account(CpiContext::new_with_signer(
        ctx.accounts.token_program.key(),
        CloseAccount {
            account: ctx.accounts.bond_vault.to_account_info(),
            destination: ctx.accounts.seller.to_account_info(),
            authority: ctx.accounts.quote.to_account_info(),
        },
        signer_seeds,
    ))?;

    let quote = &mut ctx.accounts.quote;
    quote.status = QuoteStatus::Cancelled; // terminal

    let config = &mut ctx.accounts.config;
    config.quotes_cancelled = math::add(config.quotes_cancelled, 1)?;

    emit!(QuoteCancelled {
        quote: quote_key,
        seller,
        bond_refunded: refund,
        cancelled_at: now,
    });

    Ok(())
}
