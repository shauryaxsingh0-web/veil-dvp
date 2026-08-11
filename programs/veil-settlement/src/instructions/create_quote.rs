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
    let seller = ctx.accounts.seller.key();
    let bond_mint = ctx.accounts.bond_mint.key();
    let cash_mint = ctx.accounts.cash_mint.key();

    let params = QuoteParams {
        quote_id,
        buyer,
        bond_amount,
        cash_amount,
        cash_commitment: [0u8; 64],
        expiry,
        settlement_mode,
    };

    // Shared with `create_quote_signed` (INV-03). Keeping one implementation
    // means the signed-RFQ path can never accept a quote this path refuses.
    let terms_hash = validate_and_hash(
        &params,
        &seller,
        &bond_mint,
        &cash_mint,
        &ctx.accounts.config.cluster_domain,
        now,
    )?;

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
        seller,
        buyer,
        bond_mint,
        cash_mint,
        bond_amount,
        cash_amount,
        expiry,
        terms_hash,
    });

    Ok(())
}

/// The economic terms of a quote, shared by the onchain and signed-RFQ paths.
pub struct QuoteParams {
    pub quote_id: [u8; 32],
    pub buyer: Pubkey,
    pub bond_amount: u64,
    pub cash_amount: u64,
    /// ElGamal ciphertext committing to the agreed cash amount, for a
    /// confidential quote. All-zero for a public one. This is a plain Rust
    /// struct shared between creation paths, not an instruction argument, so
    /// adding it changes no on-chain ABI.
    pub cash_commitment: [u8; 64],
    pub expiry: i64,
    pub settlement_mode: SettlementMode,
}

/// Validate the economic terms and compute the binding hash.
///
/// Factored out so `create_quote` and `create_quote_signed` cannot drift apart.
/// If the two paths validated differently, the signed-RFQ path would become a
/// way to create quotes the direct path forbids.
pub fn validate_and_hash(
    params: &QuoteParams,
    seller: &Pubkey,
    bond_mint: &Pubkey,
    cash_mint: &Pubkey,
    cluster_domain: &[u8; 32],
    now: i64,
) -> Result<[u8; 32]> {
    require!(params.bond_amount > 0, VeilError::ZeroBondAmount);
    require!(
        params.settlement_mode == SettlementMode::ConfidentialCash || params.cash_amount > 0,
        VeilError::ZeroCashAmount
    );
    require_keys_neq!(*seller, params.buyer, VeilError::SelfDealing);
    require_keys_neq!(*bond_mint, *cash_mint, VeilError::IdenticalMints);

    require!(params.expiry > now, VeilError::ExpiryInPast);
    let ttl = math::sub_i64(params.expiry, now)?;
    require!(ttl >= MIN_QUOTE_TTL_SECONDS, VeilError::ExpiryTooSoon);
    require!(ttl <= MAX_QUOTE_TTL_SECONDS, VeilError::ExpiryTooDistant);

    // A confidential quote must actually commit to an amount, and a public one
    // must not carry a commitment. Without the first check a "confidential"
    // quote would bind nothing at all; without the second, two different quotes
    // could share a terms hash preimage shape.
    match params.settlement_mode {
        SettlementMode::ConfidentialCash => {
            require!(
                params.cash_commitment != [0u8; 64],
                VeilError::MissingCashCommitment
            );
            require!(
                params.cash_amount == 0,
                VeilError::CashAmountNotConfidential
            );
        }
        SettlementMode::Public => {
            require!(
                params.cash_commitment == [0u8; 64],
                VeilError::UnexpectedCashCommitment
            );
        }
    }

    Ok(compute_terms_hash(&TermsInput {
        program_id: &crate::ID,
        cluster_domain,
        quote_id: &params.quote_id,
        seller,
        buyer: &params.buyer,
        bond_mint,
        cash_mint,
        bond_amount: params.bond_amount,
        cash_amount: params.cash_amount,
        cash_commitment: &params.cash_commitment,
        expiry: params.expiry,
        settlement_mode: params.settlement_mode,
    }))
}

/// Populate a freshly created `Quote`. Shared by both creation paths.
#[allow(clippy::too_many_arguments)]
pub fn write_quote(
    quote: &mut Quote,
    params: &QuoteParams,
    seller: Pubkey,
    bond_mint: Pubkey,
    cash_mint: Pubkey,
    terms_hash: [u8; 32],
    now: i64,
    bump: u8,
) {
    quote.version = QUOTE_SCHEMA_VERSION;
    quote.quote_id = params.quote_id;
    quote.seller = seller;
    quote.buyer = params.buyer;
    quote.bond_mint = bond_mint;
    quote.cash_mint = cash_mint;
    quote.bond_amount = params.bond_amount;
    quote.cash_amount = params.cash_amount;
    quote.cash_commitment = params.cash_commitment;
    quote.expiry = params.expiry;
    quote.created_at = now;
    quote.status = QuoteStatus::Created;
    quote.settlement_mode = params.settlement_mode;
    quote.terms_hash = terms_hash;
    quote.bump = bump; // INV-11
}

/// Create a **confidential-cash** quote.
///
/// A separate entrypoint rather than an extra argument on `create_quote`,
/// deliberately: `create_quote` is M1 surface that the public settlement path,
/// the signed-RFQ path and 120 existing tests all depend on, and widening its
/// instruction data would change an ABI those depend on for no benefit.
///
/// `cash_amount` is forced to zero — for a confidential quote the amount lives
/// in `cash_commitment`, and leaving a plaintext copy in the account would
/// defeat the entire point.
pub fn handle_create_quote_confidential<'info>(
    ctx: Context<'info, CreateQuote<'info>>,
    quote_id: [u8; 32],
    buyer: Pubkey,
    bond_amount: u64,
    cash_commitment: [u8; 64],
    expiry: i64,
) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let seller = ctx.accounts.seller.key();
    let bond_mint = ctx.accounts.bond_mint.key();
    let cash_mint = ctx.accounts.cash_mint.key();

    let params = QuoteParams {
        quote_id,
        buyer,
        bond_amount,
        cash_amount: 0,
        cash_commitment,
        expiry,
        settlement_mode: SettlementMode::ConfidentialCash,
    };

    let terms_hash = validate_and_hash(
        &params,
        &seller,
        &bond_mint,
        &cash_mint,
        &ctx.accounts.config.cluster_domain,
        now,
    )?;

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

    // ---- Fund the escrow -------------------------------------------------
    //
    // Byte-for-byte the same escrow step as the public path, and for the same
    // reason. The bond leg of a confidential quote is entirely public — see
    // `docs/PRIVACY_MODEL.md` §5, only the *cash* amount is hidden — so nothing
    // about confidentiality changes what has to happen to the bond.
    //
    // Omitting it would leave `bond_vault` created but empty, and a quote whose
    // delivery leg is a promise rather than an escrow: the buyer could not
    // verify the asset was there before accepting, and `settle_confidential`
    // would fail its `VaultUnderfunded` guard at the very last step, after the
    // buyer had funded the cash side and paid for four proof contexts.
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
        seller,
        buyer,
        bond_mint,
        cash_mint,
        bond_amount,
        // Zero, and meaningfully so: for a confidential quote the amount is in
        // `cash_commitment` on the account, never in an event.
        cash_amount: 0,
        expiry,
        terms_hash,
    });

    Ok(())
}
