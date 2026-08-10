//! Atomic public delivery-versus-payment.
//!
//! **This file is the whole product.** Everything else is scaffolding around
//! the guarantee implemented here: the bond moves if and only if the cash
//! moves.
//!
//! The mechanism is not clever, and that is the point. Both `transfer_checked`
//! CPIs are emitted from **one instruction**. Solana commits a transaction
//! atomically — if any instruction in it returns `Err`, the runtime discards
//! every account write the transaction made. So there is no ordering to get
//! right, no compensating transaction, no unwind path to test. Either both
//! transfers happened, or the chain never saw either of them.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::{
    constants::*,
    error::VeilError,
    events::SettlementExecuted,
    math,
    state::{compute_terms_hash, Config, Quote, QuoteStatus, SettlementMode, TermsInput},
};

/// Note the `Box` on every deserialized account.
///
/// A Solana BPF stack frame is 4 KB. Anchor deserializes each account into the
/// `Accounts` struct, which lives on the stack — and this instruction needs
/// eight of them, including four token accounts and two mints. Unboxed, that
/// overflows the frame and the program dies with
/// `Access violation in stack frame N`, which is a memory error rather than a
/// helpful message about account sizes. `Box` moves the payload to the heap.
///
/// This is the single most common way a working Anchor instruction breaks when
/// you add "just one more account".
#[derive(Accounts)]
pub struct SettlePublic<'info> {
    /// Whoever submits and pays for the transaction. Bound to the buyer:
    /// settlement is the buyer taking delivery, so the buyer authorises it.
    #[account(mut)]
    pub settler: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = !config.paused @ VeilError::ProtocolPaused,
    )]
    pub config: Box<Account<'info, Config>>,

    #[account(
        mut,
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                          // INV-11
        // INV-06: only an accepted quote settles, and settlement sets a
        // terminal status, so a replay finds the wrong status and fails.
        constraint = quote.status == QuoteStatus::Accepted @ VeilError::InvalidQuoteStatus,
        // INV-04
        constraint = quote.buyer == settler.key() @ VeilError::NotBuyer,
        constraint = quote.settlement_mode == SettlementMode::Public
            @ VeilError::WrongSettlementMode,
    )]
    pub quote: Box<Account<'info, Quote>>,

    #[account(constraint = bond_mint.key() == quote.bond_mint @ VeilError::MintMismatch)]
    pub bond_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(constraint = cash_mint.key() == quote.cash_mint @ VeilError::MintMismatch)]
    pub cash_mint: Box<InterfaceAccount<'info, Mint>>,

    /// INV-08: the vaults are PDAs of this quote. A substituted vault does not
    /// match the derivation and the constraint fails before any value moves.
    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), bond_mint.key().as_ref()],
        bump,
        constraint = bond_vault.amount >= quote.bond_amount @ VeilError::VaultUnderfunded,
    )]
    pub bond_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), cash_mint.key().as_ref()],
        bump,
        constraint = cash_vault.amount >= quote.cash_amount @ VeilError::VaultUnderfunded,
    )]
    pub cash_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// INV-09: the bond destination is not a free parameter. It must be a token
    /// account for the quote's bond mint **owned by the quote's buyer**. An
    /// attacker cannot redirect delivery to an account they control.
    ///
    /// Owner-binding rather than strict ATA-derivation is deliberate: a party
    /// may legitimately hold several accounts for a mint, and what actually
    /// matters for security is *who owns the destination*, not which of their
    /// accounts it is.
    #[account(
        mut,
        constraint = buyer_bond_account.mint == quote.bond_mint @ VeilError::MintMismatch,
        constraint = buyer_bond_account.owner == quote.buyer
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub buyer_bond_account: Box<InterfaceAccount<'info, TokenAccount>>,

    /// INV-09: likewise, payment can only land in an account owned by the seller.
    #[account(
        mut,
        constraint = seller_cash_account.mint == quote.cash_mint @ VeilError::MintMismatch,
        constraint = seller_cash_account.owner == quote.seller
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub seller_cash_account: Box<InterfaceAccount<'info, TokenAccount>>,

    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handle_settle_public<'info>(ctx: Context<'info, SettlePublic<'info>>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let quote = &ctx.accounts.quote;

    // INV-07: expired quotes never settle. Exclusive boundary.
    require!(now < quote.expiry, VeilError::QuoteExpired);

    // ---- INV-03: re-derive the terms from the accounts actually supplied ---
    //
    // The account constraints above already pin each account to the quote.
    // Recomputing the hash is defence in depth: it re-checks the *economic*
    // content as one value, so a future refactor that loosens a constraint by
    // accident still cannot change what trade gets executed.
    let recomputed = compute_terms_hash(&TermsInput {
        program_id: &crate::ID,
        cluster_domain: &ctx.accounts.config.cluster_domain,
        quote_id: &quote.quote_id,
        seller: &quote.seller,
        buyer: &quote.buyer,
        bond_mint: &ctx.accounts.bond_mint.key(),
        cash_mint: &ctx.accounts.cash_mint.key(),
        bond_amount: quote.bond_amount,
        cash_amount: quote.cash_amount,
        cash_commitment: &quote.cash_commitment,
        expiry: quote.expiry,
        settlement_mode: quote.settlement_mode,
    });
    require!(recomputed == quote.terms_hash, VeilError::TermsHashMismatch);

    // Copy what the CPIs need before taking a mutable borrow of the quote.
    let seller = quote.seller;
    let quote_id = quote.quote_id;
    let bump = quote.bump;
    let bond_amount = quote.bond_amount;
    let cash_amount = quote.cash_amount;
    let quote_key = quote.key();

    // The vaults' authority is the `Quote` PDA, so the program signs as that
    // exact quote — not as a global authority.
    let signer_seeds: &[&[&[u8]]] = &[&[QUOTE_SEED, seller.as_ref(), quote_id.as_ref(), &[bump]]];

    // ======================================================================
    // BOTH LEGS. ONE INSTRUCTION. (INV-01, INV-13)
    //
    // Leg 1 is the delivery. For a mint carrying a transfer hook, Token-2022
    // calls the eligibility hook inside this CPI, and the hook can veto — which
    // fails leg 1, fails this instruction, and therefore discards everything.
    // ======================================================================
    crate::token_cpi::transfer_checked_with_hook(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.bond_vault.to_account_info(),
        &ctx.accounts.bond_mint.to_account_info(),
        &ctx.accounts.buyer_bond_account.to_account_info(),
        &ctx.accounts.quote.to_account_info(),
        bond_amount,
        ctx.accounts.bond_mint.decimals,
        ctx.remaining_accounts,
        signer_seeds,
    )?;

    // Leg 2 is the payment. If this returns Err — insufficient funds, a frozen
    // account, anything — leg 1 above is never committed. Not reversed:
    // never committed.
    // The same helper for symmetry. The cash mint carries no transfer hook, so
    // this degrades to a plain `transfer_checked` — but routing both legs
    // through one path means a future confidential or hook-enabled cash mint
    // does not need this call site changed again.
    crate::token_cpi::transfer_checked_with_hook(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.cash_vault.to_account_info(),
        &ctx.accounts.cash_mint.to_account_info(),
        &ctx.accounts.seller_cash_account.to_account_info(),
        &ctx.accounts.quote.to_account_info(),
        cash_amount,
        ctx.accounts.cash_mint.decimals,
        ctx.remaining_accounts,
        signer_seeds,
    )?;
    // ======================================================================

    let quote = &mut ctx.accounts.quote;
    quote.status = QuoteStatus::Settled; // INV-06: terminal

    let config = &mut ctx.accounts.config;
    config.quotes_settled = math::add(config.quotes_settled, 1)?; // INV-10

    emit!(SettlementExecuted {
        quote: quote_key,
        seller,
        buyer: ctx.accounts.settler.key(),
        bond_mint: ctx.accounts.bond_mint.key(),
        cash_mint: ctx.accounts.cash_mint.key(),
        bond_amount,
        // Public mode only. The confidential path emits the ciphertext
        // commitment here instead — emitting the amount would defeat the point.
        cash_amount,
        settled_at: now,
        terms_hash: recomputed,
    });

    msg!("Veil DvP settled atomically (DEMO — mock assets)");
    Ok(())
}
