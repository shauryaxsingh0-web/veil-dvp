use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, CloseAccount, Mint, TokenAccount, TokenInterface};

use crate::{constants::*, error::VeilError, events::QuarantineReleased, state::Quarantine};

/// The beneficiary withdraws their quarantined assets.
///
/// **The transfer hook still applies.** The destination is an account the
/// beneficiary owns, so the hook checks the beneficiary's eligibility exactly
/// as it would for any other transfer. A still-revoked beneficiary gets
/// `DestinationNotAuthorized` and the assets stay put.
///
/// That is the correct behaviour, and it is worth being explicit about: this
/// instruction is **not** an escape hatch from compliance. It is an escape
/// hatch from the *quote lifecycle* — it lets a quote close and its rent be
/// recovered while the underlying compliance question remains unresolved.
#[derive(Accounts)]
pub struct ReleaseQuarantine<'info> {
    /// INV-04: only the beneficiary. The administrator who created the
    /// quarantine has no signing path here.
    #[account(mut)]
    pub beneficiary: Signer<'info>,

    pub mint: Box<InterfaceAccount<'info, Mint>>,

    #[account(
        mut,
        seeds = [QUARANTINE_SEED, mint.key().as_ref(), beneficiary.key().as_ref()],
        bump = quarantine.bump,                                     // INV-11
        constraint = quarantine.beneficiary == beneficiary.key()
            @ VeilError::NotQuarantineBeneficiary,
        constraint = quarantine.mint == mint.key() @ VeilError::MintMismatch,
        close = beneficiary,
    )]
    pub quarantine: Box<Account<'info, Quarantine>>,

    #[account(
        mut,
        seeds = [VAULT_SEED, quarantine.key().as_ref(), mint.key().as_ref()],
        bump,
    )]
    pub quarantine_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// INV-09: payout only to an account the beneficiary owns.
    #[account(
        mut,
        constraint = destination.mint == mint.key() @ VeilError::MintMismatch,
        constraint = destination.owner == beneficiary.key()
            @ VeilError::TokenAccountOwnerMismatch,
    )]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,

    pub token_program: Interface<'info, TokenInterface>,
}

pub fn handle_release_quarantine<'info>(
    ctx: Context<'info, ReleaseQuarantine<'info>>,
) -> Result<()> {
    let amount = ctx.accounts.quarantine_vault.amount;
    require!(amount > 0, VeilError::QuarantineEmpty);

    let mint_key = ctx.accounts.mint.key();
    let beneficiary = ctx.accounts.beneficiary.key();
    let bump = ctx.accounts.quarantine.bump;

    let signer_seeds: &[&[&[u8]]] = &[&[
        QUARANTINE_SEED,
        mint_key.as_ref(),
        beneficiary.as_ref(),
        &[bump],
    ]];

    // If the beneficiary is still ineligible the hook vetoes here, this
    // instruction fails, and the `close = beneficiary` on the quarantine
    // account is discarded along with everything else. The quarantine survives
    // intact for a later attempt (INV-13).
    crate::token_cpi::transfer_checked_with_hook(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.quarantine_vault.to_account_info(),
        &ctx.accounts.mint.to_account_info(),
        &ctx.accounts.destination.to_account_info(),
        &ctx.accounts.quarantine.to_account_info(),
        amount,
        ctx.accounts.mint.decimals,
        ctx.remaining_accounts,
        signer_seeds,
    )?;

    token_interface::close_account(CpiContext::new_with_signer(
        ctx.accounts.token_program.key(),
        CloseAccount {
            account: ctx.accounts.quarantine_vault.to_account_info(),
            destination: ctx.accounts.beneficiary.to_account_info(),
            authority: ctx.accounts.quarantine.to_account_info(),
        },
        signer_seeds,
    ))?;

    emit!(QuarantineReleased {
        beneficiary,
        mint: mint_key,
        amount,
    });

    Ok(())
}
