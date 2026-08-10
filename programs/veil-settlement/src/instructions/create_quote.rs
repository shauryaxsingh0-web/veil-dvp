use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::{
    constants::*,
    error::VeilError,
    events::QuoteCreated,
    math,
    state::{compute_terms_hash, Config, Quote, QuoteStatus, SettlementMode, TermsInput},
};

#[derive(Accounts)]
#[instruction(quote_id: [u8; 32])]
pub struct CreateQuote<'info> {
    #[account(mut)]
    pub seller: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,                                    // INV-11
        constraint = !config.paused @ VeilError::ProtocolPaused,
    )]
    pub config: Account<'info, Config>,

    pub bond_mint: InterfaceAccount<'info, Mint>,
    pub cash_mint: InterfaceAccount<'info, Mint>,

    /// INV-06: seeding by `(seller, quote_id)` is what makes a duplicate nonce
    /// impossible. A second `create_quote` with the same pair targets an
    /// address that already holds an account, and `init` refuses to overwrite.
    /// No separate replay table, no bookkeeping to get wrong.
    #[account(
        init,
        payer = seller,
        space = Quote::SPACE,
        seeds = [QUOTE_SEED, seller.key().as_ref(), quote_id.as_ref()],
        bump
    )]
    pub quote: Account<'info, Quote>,

    /// The seller's own bond account. Constrained to the quote's bond mint and
    /// to the seller's authority, so a seller cannot fund the escrow out of
    /// somebody else's account (INV-08).
    #[account(
        mut,
        constraint = seller_bond_account.mint == bond_mint.key() @ VeilError::MintMismatch,
        constraint = seller_bond_account.owner == seller.key()
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub seller_bond_account: InterfaceAccount<'info, TokenAccount>,

    /// Escrow vault holding the bond until the trade settles or unwinds.
    ///
    /// Authority is the `Quote` PDA — not the program at large, and not a
    /// delegate on the seller's live account. The vault can only ever be moved
    /// by an instruction that signs as this specific quote (INV-14).
    #[account(
        init,
        payer = seller,
        seeds = [VAULT_SEED, quote.key().as_ref(), bond_mint.key().as_ref()],
        bump,
        token::mint = bond_mint,
        token::authority = quote,
        token::token_program = token_program,
    )]
    pub bond_vault: InterfaceAccount<'info, TokenAccount>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

#[allow(clippy::too_many_arguments)]
pub fn handle_create_quote<'info>(
    ctx: Context<'info, CreateQuote<'info>>,
    quote_id: [u8; 32],
    buyer: Pubkey,
    bond_amount: u64,
    cash_amount: u64,
    expiry: i64,
    settlement_mode: SettlementMode,
) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;

    // ---- Economic sanity -------------------------------------------------
    require!(bond_amount > 0, VeilError::ZeroBondAmount);
    require!(
        settlement_mode == SettlementMode::ConfidentialCash || cash_amount > 0,
        VeilError::ZeroCashAmount
    );
    require_keys_neq!(ctx.accounts.seller.key(), buyer, VeilError::SelfDealing);
    require_keys_neq!(
        ctx.accounts.bond_mint.key(),
        ctx.accounts.cash_mint.key(),
        VeilError::IdenticalMints
    );

    // ---- Expiry bounds (INV-07) -----------------------------------------
    require!(expiry > now, VeilError::ExpiryInPast);
    let ttl = math::sub_i64(expiry, now)?;
    require!(ttl >= MIN_QUOTE_TTL_SECONDS, VeilError::ExpiryTooSoon);
    require!(ttl <= MAX_QUOTE_TTL_SECONDS, VeilError::ExpiryTooDistant);

    // Confidential mode is not implemented yet. Fail loudly rather than accept
    // a quote we cannot settle — a quote that can never be settled would lock
    // the seller's bonds in escrow until expiry.
    require!(
        settlement_mode == SettlementMode::Public,
        VeilError::ConfidentialNotImplemented
    );

    let quote_key = ctx.accounts.quote.key();
    let cash_commitment = [0u8; 64];

    // ---- Bind the terms (INV-03) ----------------------------------------
    let terms_hash = compute_terms_hash(&TermsInput {
        program_id: &crate::ID,
        cluster_domain: &ctx.accounts.config.cluster_domain,
        quote_id: &quote_id,
        seller: &ctx.accounts.seller.key(),
        buyer: &buyer,
        bond_mint: &ctx.accounts.bond_mint.key(),
        cash_mint: &ctx.accounts.cash_mint.key(),
        bond_amount,
        cash_amount,
        cash_commitment: &cash_commitment,
        expiry,
        settlement_mode,
    });

    let quote = &mut ctx.accounts.quote;
    quote.version = QUOTE_SCHEMA_VERSION;
    quote.quote_id = quote_id;
    quote.seller = ctx.accounts.seller.key();
    quote.buyer = buyer;
    quote.bond_mint = ctx.accounts.bond_mint.key();
    quote.cash_mint = ctx.accounts.cash_mint.key();
    quote.bond_amount = bond_amount;
    quote.cash_amount = cash_amount;
    quote.cash_commitment = cash_commitment;
    quote.expiry = expiry;
    quote.created_at = now;
    quote.status = QuoteStatus::Created;
    quote.settlement_mode = settlement_mode;
    quote.terms_hash = terms_hash;
    quote.bump = ctx.bumps.quote; // INV-11

    // ---- Fund the escrow -------------------------------------------------
    //
    // The seller parts with the bonds now. That is the point: at acceptance
    // time the buyer must be able to verify the asset is actually there, not
    // merely promised.
    // Hook-aware: for a hook-enabled bond mint the eligibility hook runs inside
    // this CPI and can veto, which fails `create_quote` entirely. The seller
    // must therefore be an approved participant to even publish a quote.
    crate::token_cpi::transfer_checked_with_hook(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.seller_bond_account.to_account_info(),
        &ctx.accounts.bond_mint.to_account_info(),
        &ctx.accounts.bond_vault.to_account_info(),
        &ctx.accounts.seller.to_account_info(),
        bond_amount,
        ctx.accounts.bond_mint.decimals,
        ctx.remaining_accounts,
        &[],
    )?;

    let config = &mut ctx.accounts.config;
    config.quotes_created = math::add(config.quotes_created, 1)?; // INV-10

    emit!(QuoteCreated {
        quote: quote_key,
        quote_id,
        seller: ctx.accounts.seller.key(),
        buyer,
        bond_mint: ctx.accounts.bond_mint.key(),
        cash_mint: ctx.accounts.cash_mint.key(),
        bond_amount,
        cash_amount,
        expiry,
        terms_hash,
    });

    Ok(())
}
