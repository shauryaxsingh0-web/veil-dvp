use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, Mint, TokenAccount, TokenInterface, TransferChecked};

use crate::{
    constants::*,
    error::VeilError,
    events::QuoteAccepted,
    state::{Config, Quote, QuoteStatus},
};

#[derive(Accounts)]
pub struct AcceptQuote<'info> {
    #[account(mut)]
    pub buyer: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = !config.paused @ VeilError::ProtocolPaused,
    )]
    pub config: Account<'info, Config>,

    /// INV-04: the quote names its buyer at creation, and only that key may
    /// accept. INV-06: the status guard means an already-accepted or terminal
    /// quote cannot be accepted again.
    #[account(
        mut,
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                     // INV-11
        constraint = quote.status == QuoteStatus::Created @ VeilError::InvalidQuoteStatus,
        constraint = quote.buyer == buyer.key() @ VeilError::NotBuyer,
    )]
    pub quote: Account<'info, Quote>,

    #[account(
        constraint = cash_mint.key() == quote.cash_mint @ VeilError::MintMismatch,
    )]
    pub cash_mint: InterfaceAccount<'info, Mint>,

    #[account(
        mut,
        constraint = buyer_cash_account.mint == quote.cash_mint @ VeilError::MintMismatch,
        constraint = buyer_cash_account.owner == buyer.key()
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub buyer_cash_account: InterfaceAccount<'info, TokenAccount>,

    /// Escrow vault for the cash leg. Same design as the bond vault: authority
    /// is this specific `Quote` PDA, so the program never holds a standing
    /// claim on the buyer's wallet (INV-14).
    #[account(
        init,
        payer = buyer,
        seeds = [VAULT_SEED, quote.key().as_ref(), cash_mint.key().as_ref()],
        bump,
        token::mint = cash_mint,
        token::authority = quote,
        token::token_program = token_program,
    )]
    pub cash_vault: InterfaceAccount<'info, TokenAccount>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn handle_accept_quote(ctx: Context<AcceptQuote>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;

    // INV-07: exclusive boundary — at exactly `expiry` the quote is already dead.
    require!(now < ctx.accounts.quote.expiry, VeilError::QuoteExpired);

    let cash_amount = ctx.accounts.quote.cash_amount;

    // The buyer's cash goes into escrow now. After this instruction both legs
    // are held by the protocol, and settlement is a pure swap of two vaults —
    // which is what lets the whole thing fit in one instruction later.
    token_interface::transfer_checked(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            TransferChecked {
                from: ctx.accounts.buyer_cash_account.to_account_info(),
                mint: ctx.accounts.cash_mint.to_account_info(),
                to: ctx.accounts.cash_vault.to_account_info(),
                authority: ctx.accounts.buyer.to_account_info(),
            },
        ),
        cash_amount,
        ctx.accounts.cash_mint.decimals,
    )?;

    let quote = &mut ctx.accounts.quote;
    quote.status = QuoteStatus::Accepted;

    emit!(QuoteAccepted {
        quote: quote.key(),
        buyer: ctx.accounts.buyer.key(),
        cash_amount,
        accepted_at: now,
    });

    Ok(())
}
