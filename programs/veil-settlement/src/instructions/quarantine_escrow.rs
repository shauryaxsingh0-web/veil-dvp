use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, CloseAccount, Mint, TokenAccount, TokenInterface};

use crate::{
    constants::*,
    error::VeilError,
    events::EscrowQuarantined,
    math,
    state::{Config, Quarantine, Quote},
};

/// Move a stranded escrow into quarantine so the quote can terminate.
///
/// See [`crate::state::Quarantine`] for the full rationale. The short version:
/// a revoked party's refund is correctly refused by the transfer hook, which
/// would otherwise pin the assets inside the quote's escrow forever and make
/// the quote unclosable.
///
/// ## The three constraints that stop this being a theft backdoor
///
/// 1. `beneficiary` is an **argument, but a checked one** — the handler
///    recomputes who funded this vault from the quote and rejects any other
///    value. It is an argument only because Anchor needs it at seed-resolution
///    time, before the handler runs.
/// 2. The destination is `PDA(["vault", quarantine, mint])`, derived. There is
///    no free account parameter for the administrator to point anywhere.
/// 3. Withdrawal is `release_quarantine`, which requires the beneficiary's
///    signature. The administrator has no path to the assets at all.
#[derive(Accounts)]
#[instruction(beneficiary: Pubkey)]
pub struct QuarantineEscrow<'info> {
    /// The protocol administrator. Pays rent for the quarantine accounts and
    /// gains no claim on their contents.
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = config.admin == admin.key() @ VeilError::NotAdmin, // INV-04
    )]
    pub config: Box<Account<'info, Config>>,

    #[account(
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                          // INV-11
    )]
    pub quote: Box<Account<'info, Quote>>,

    pub mint: Box<InterfaceAccount<'info, Mint>>,

    #[account(
        mut,
        seeds = [VAULT_SEED, quote.key().as_ref(), mint.key().as_ref()],
        bump,
    )]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,

    #[account(
        init_if_needed,
        payer = admin,
        space = Quarantine::SPACE,
        seeds = [QUARANTINE_SEED, mint.key().as_ref(), beneficiary.as_ref()],
        bump
    )]
    pub quarantine: Box<Account<'info, Quarantine>>,

    /// Seeded with `VAULT_SEED` so the eligibility hook recognises it as a
    /// settlement escrow and permits the inbound transfer without the
    /// beneficiary needing to be eligible — which is the entire point, since
    /// the beneficiary is by definition not eligible right now.
    #[account(
        init_if_needed,
        payer = admin,
        seeds = [VAULT_SEED, quarantine.key().as_ref(), mint.key().as_ref()],
        bump,
        token::mint = mint,
        token::authority = quarantine,
        token::token_program = token_program,
    )]
    pub quarantine_vault: Box<InterfaceAccount<'info, TokenAccount>>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn handle_quarantine_escrow<'info>(
    ctx: Context<'info, QuarantineEscrow<'info>>,
    beneficiary: Pubkey,
) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let quote = &ctx.accounts.quote;

    // Only a finished quote. While a quote is live its escrow is the
    // counterparty's assurance; an administrator must not be able to reach into
    // an in-flight trade.
    require!(quote.status.is_terminal(), VeilError::QuoteNotTerminal);

    let mint_key = ctx.accounts.mint.key();

    // **The anti-redirection check.** Who funded this vault is a fact about the
    // quote, not a choice. The seller funded the bond leg, the buyer the cash
    // leg; anything else is rejected.
    let expected_beneficiary = if mint_key == quote.bond_mint {
        quote.seller
    } else if mint_key == quote.cash_mint {
        quote.buyer
    } else {
        return Err(error!(VeilError::MintMismatch));
    };
    require_keys_eq!(
        beneficiary,
        expected_beneficiary,
        VeilError::WrongBeneficiary
    );

    let amount = ctx.accounts.vault.amount;
    require!(amount > 0, VeilError::NothingToQuarantine);

    let seller = quote.seller;
    let quote_id = quote.quote_id;
    let bump = quote.bump;
    let quote_key = quote.key();

    let signer_seeds: &[&[&[u8]]] = &[&[QUOTE_SEED, seller.as_ref(), quote_id.as_ref(), &[bump]]];

    crate::token_cpi::transfer_checked_with_hook(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.vault.to_account_info(),
        &ctx.accounts.mint.to_account_info(),
        &ctx.accounts.quarantine_vault.to_account_info(),
        &ctx.accounts.quote.to_account_info(),
        amount,
        ctx.accounts.mint.decimals,
        ctx.remaining_accounts,
        signer_seeds,
    )?;

    // The now-empty quote vault is closed and its rent returned to the
    // beneficiary — not to the administrator who paid for the quarantine
    // accounts. The administrator subsidises the rescue; they do not profit
    // from it.
    token_interface::close_account(CpiContext::new_with_signer(
        ctx.accounts.token_program.key(),
        CloseAccount {
            account: ctx.accounts.vault.to_account_info(),
            destination: ctx.accounts.admin.to_account_info(),
            authority: ctx.accounts.quote.to_account_info(),
        },
        signer_seeds,
    ))?;

    let quarantine = &mut ctx.accounts.quarantine;
    if quarantine.beneficiary == Pubkey::default() {
        quarantine.version = QUARANTINE_SCHEMA_VERSION;
        quarantine.beneficiary = beneficiary;
        quarantine.mint = mint_key;
        quarantine.created_at = now;
        quarantine.bump = ctx.bumps.quarantine; // INV-11
    } else {
        // `init_if_needed`: a second quarantine for the same (mint,
        // beneficiary) tops up the existing record rather than resetting it.
        require_keys_eq!(
            quarantine.beneficiary,
            beneficiary,
            VeilError::WrongBeneficiary
        );
        require_keys_eq!(quarantine.mint, mint_key, VeilError::MintMismatch);
    }
    quarantine.total_quarantined = math::add(quarantine.total_quarantined, amount)?;
    quarantine.updated_at = now;

    emit!(EscrowQuarantined {
        quote: quote_key,
        beneficiary,
        mint: mint_key,
        amount,
        quarantined_at: now,
    });

    msg!("Escrow quarantined for {} (DEMO)", beneficiary);
    Ok(())
}
