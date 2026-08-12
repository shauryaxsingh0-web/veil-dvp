use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, CloseAccount, Mint, TokenAccount, TokenInterface};

use crate::{constants::*, error::VeilError, events::EscrowReclaimed, state::Quote};

/// Withdraw your own escrowed assets from a terminal quote, and close the vault.
///
/// One instruction serves both sides: the seller reclaims the bond vault, the
/// buyer reclaims the cash vault. Which one you are is derived from the signer
/// and the mint, never passed in.
///
/// Works at zero balance too, which is how a **settled** quote's empty vaults
/// get closed and their rent returned (INV-14).
#[derive(Accounts)]
pub struct ReclaimEscrow<'info> {
    /// The party that funded this vault. Receives both the tokens and the
    /// vault's rent.
    #[account(mut)]
    pub claimant: Signer<'info>,

    #[account(
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                          // INV-11
    )]
    pub quote: Account<'info, Quote>,

    pub mint: InterfaceAccount<'info, Mint>,

    /// INV-08: the vault is a PDA of `(quote, mint)`. A substituted vault does
    /// not match the derivation and fails before anything moves.
    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), mint.key().as_ref()],
        bump,
    )]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// INV-09: the payout can only land in an account the claimant owns.
    #[account(
        mut,
        constraint = destination.mint == mint.key() @ VeilError::MintMismatch,
        constraint = destination.owner == claimant.key()
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,

    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handle_reclaim_escrow<'info>(ctx: Context<'info, ReclaimEscrow<'info>>) -> Result<()> {
    let quote = &ctx.accounts.quote;

    // Only a finished quote releases its escrow. While a quote is live the
    // escrow is the counterparty's assurance that the assets are really there.
    require!(quote.status.is_terminal(), VeilError::QuoteNotTerminal);

    let mint_key = ctx.accounts.mint.key();
    let claimant = ctx.accounts.claimant.key();

    // INV-04: you may only reclaim the leg you funded. The seller funded the
    // bond vault at `create_quote`; the buyer funded the cash vault at
    // `accept_quote`. Anything else is somebody else's money.
    let is_seller_bond = claimant == quote.seller && mint_key == quote.bond_mint;
    let is_buyer_cash = claimant == quote.buyer && mint_key == quote.cash_mint;
    require!(is_seller_bond || is_buyer_cash, VeilError::NotVaultFunder);

    let seller = quote.seller;
    let quote_id = quote.quote_id;
    let bump = quote.bump;
    let quote_key = quote.key();
    let amount = ctx.accounts.vault.amount;

    // A vault that was prepared for confidential transfers holds its value in a
    // ciphertext, not in `vault.amount`. Closing it here would either destroy
    // that value or — because `closable()` compares against the *zeroed* byte
    // pattern — fail with a Token-2022 error that says nothing about what to do.
    //
    // Refuse by name instead, and name the remedy: `withdraw_confidential_escrow`
    // recovers the balance and leaves the vault genuinely closable, after which
    // this instruction works unchanged. This is the route for an **expired**
    // confidential quote as much as a settled one.
    require!(
        !crate::instructions::withdraw_confidential_escrow::holds_confidential_balance(
            &ctx.accounts.vault.to_account_info()
        )?,
        VeilError::ConfidentialBalanceMustBeWithdrawnFirst
    );

    let signer_seeds: &[&[&[u8]]] = &[&[QUOTE_SEED, seller.as_ref(), quote_id.as_ref(), &[bump]]];

    // Skip a zero-amount transfer. It would be a no-op that still invokes the
    // transfer hook, so a settled quote's empty vaults could not be closed by a
    // party who had since been revoked — turning rent recovery into a
    // compliance question, which it is not.
    if amount > 0 {
        crate::token_cpi::transfer_checked_with_hook(
            &ctx.accounts.token_program.to_account_info(),
            &ctx.accounts.vault.to_account_info(),
            &ctx.accounts.mint.to_account_info(),
            &ctx.accounts.destination.to_account_info(),
            &ctx.accounts.quote.to_account_info(),
            amount,
            ctx.accounts.mint.decimals,
            ctx.remaining_accounts,
            signer_seeds,
        )?;
    }

    // INV-14: the vault is closed, not merely emptied.
    token_interface::close_account(CpiContext::new_with_signer(
        ctx.accounts.token_program.key(),
        CloseAccount {
            account: ctx.accounts.vault.to_account_info(),
            destination: ctx.accounts.claimant.to_account_info(),
            authority: ctx.accounts.quote.to_account_info(),
        },
        signer_seeds,
    ))?;

    emit!(EscrowReclaimed {
        quote: quote_key,
        claimant,
        mint: mint_key,
        amount,
    });

    Ok(())
}
