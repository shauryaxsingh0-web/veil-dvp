//! Create a quote from an **offchain, seller-signed RFQ**.
//!
//! ## What this buys over `create_quote`
//!
//! `create_quote` binds the terms to the *transaction* the seller signed. This
//! instruction additionally requires a standalone Ed25519 signature by the
//! seller over the domain-separated terms hash, verified by the runtime's
//! native precompile.
//!
//! The signature is a **portable artifact**. A buyer can be handed it over any
//! channel, verify offchain exactly what the seller committed to, and know that
//! the chain will refuse to create anything else — a relayer or a compromised
//! frontend cannot alter a single field between negotiation and creation
//! without invalidating it.
//!
//! Because the hash covers the program ID and the configured cluster domain, a
//! quote signed for this deployment on devnet is meaningless anywhere else.
//!
//! ## Honest limitation
//!
//! The seller must **still sign the transaction**, because escrowing the bond
//! moves the seller's own tokens and Token-2022 requires their authority. So
//! this is not yet a fully delegated RFQ where the buyer alone submits.
//! Removing the seller's transaction signature needs a delegation or
//! pre-funded-vault model, and the delegate design was deliberately rejected
//! under INV-14. This is documented in `docs/LIMITATIONS.md` rather than
//! papered over — the cryptographic machinery is real and complete; the
//! workflow is one step short of the full RFQ story.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::{
    constants::*,
    error::VeilError,
    events::QuoteCreated,
    instructions::create_quote::{validate_and_hash, write_quote, QuoteParams},
    math, rfq,
    state::{Config, Quote, SettlementMode},
};

#[derive(Accounts)]
#[instruction(quote_id: [u8; 32])]
pub struct CreateQuoteSigned<'info> {
    #[account(mut)]
    pub seller: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,                                    // INV-11
        constraint = !config.paused @ VeilError::ProtocolPaused,
    )]
    pub config: Box<Account<'info, Config>>,

    pub bond_mint: Box<InterfaceAccount<'info, Mint>>,
    pub cash_mint: Box<InterfaceAccount<'info, Mint>>,

    #[account(
        init,
        payer = seller,
        space = Quote::SPACE,
        seeds = [QUOTE_SEED, seller.key().as_ref(), quote_id.as_ref()],
        bump
    )]
    pub quote: Box<Account<'info, Quote>>,

    #[account(
        mut,
        constraint = seller_bond_account.mint == bond_mint.key() @ VeilError::MintMismatch,
        constraint = seller_bond_account.owner == seller.key()
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub seller_bond_account: Box<InterfaceAccount<'info, TokenAccount>>,

    #[account(
        init,
        payer = seller,
        seeds = [VAULT_SEED, quote.key().as_ref(), bond_mint.key().as_ref()],
        bump,
        token::mint = bond_mint,
        token::authority = quote,
        token::token_program = token_program,
    )]
    pub bond_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// CHECK: address is pinned to the canonical instructions sysvar, and
    /// `rfq::verify_seller_signature` re-checks it. Read-only introspection —
    /// nothing is deserialized as program state.
    #[account(address = solana_sdk_ids::sysvar::instructions::ID
        @ VeilError::InvalidInstructionsSysvar)]
    pub instructions_sysvar: UncheckedAccount<'info>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

#[allow(clippy::too_many_arguments)]
pub fn handle_create_quote_signed<'info>(
    ctx: Context<'info, CreateQuoteSigned<'info>>,
    quote_id: [u8; 32],
    buyer: Pubkey,
    bond_amount: u64,
    cash_amount: u64,
    expiry: i64,
    settlement_mode: SettlementMode,
) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let seller = ctx.accounts.seller.key();
    let bond_mint = ctx.accounts.bond_mint.key();
    let cash_mint = ctx.accounts.cash_mint.key();

    let params = QuoteParams {
        quote_id,
        buyer,
        bond_amount,
        cash_amount,
        // The signed-RFQ path stays public-only for now: an offchain RFQ that
        // committed to a confidential amount would need the commitment inside
        // the signed preimage, which is M5 work.
        cash_commitment: [0u8; 64],
        expiry,
        settlement_mode,
    };

    // Identical validation and hashing to the direct path — shared code, so the
    // signed path can never accept a quote the direct path would refuse.
    let terms_hash = validate_and_hash(
        &params,
        &seller,
        &bond_mint,
        &cash_mint,
        &ctx.accounts.config.cluster_domain,
        now,
    )?;

    // INV-21: the seller must have signed *these* terms, verified by the native
    // Ed25519 precompile in the immediately preceding instruction.
    rfq::verify_seller_signature(&ctx.accounts.instructions_sysvar, &seller, &terms_hash)?;

    let quote_key = ctx.accounts.quote.key();
    let quote_bump = ctx.bumps.quote;
    write_quote(
        &mut ctx.accounts.quote,
        &params,
        seller,
        bond_mint,
        cash_mint,
        terms_hash,
        now,
        quote_bump,
    );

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
    config.quotes_created = math::add(config.quotes_created, 1)?;

    emit!(QuoteCreated {
        quote: quote_key,
        quote_id,
        seller,
        buyer,
        bond_mint,
        cash_mint,
        bond_amount,
        cash_amount,
        expiry,
        terms_hash,
    });

    msg!("Quote created from a signed offchain RFQ");
    Ok(())
}
