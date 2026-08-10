use anchor_lang::prelude::*;

use crate::{
    constants::*,
    error::VeilError,
    events::QuoteExpired,
    state::{Quote, QuoteStatus},
};

/// Mark a quote expired. **Moves no tokens.**
///
/// ## Why this instruction deliberately does nothing with the escrow
///
/// The obvious design is "expire and refund in one step". That design has a
/// fatal property under a compliance hook: if either refund leg is vetoed —
/// because a party was revoked between acceptance and expiry — the whole
/// instruction fails, and the quote can *never* leave a non-terminal state.
/// Liveness of the state machine would depend on the compliance policy, which
/// is exactly backwards.
///
/// So expiry is split. This instruction only advances the status, touches no
/// token program, and therefore **always succeeds** once the clock passes
/// expiry. Withdrawal is a separate, per-party step (`reclaim_escrow`), and the
/// deadlocked case has its own explicit path (`quarantine_escrow`).
///
/// It is permissionless on purpose: anyone may push a dead quote into its
/// terminal state. There is nothing to gain by doing so — no funds move — and
/// requiring a specific signer would mean a quote could be held open by a party
/// who simply declines to act.
#[derive(Accounts)]
pub struct ExpireQuote<'info> {
    /// Anyone. Not `mut`: this instruction pays out nothing.
    pub cranker: Signer<'info>,

    #[account(
        mut,
        seeds = [QUOTE_SEED, quote.seller.as_ref(), quote.quote_id.as_ref()],
        bump = quote.bump,                                          // INV-11
    )]
    pub quote: Account<'info, Quote>,
}

pub fn handle_expire_quote(ctx: Context<ExpireQuote>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let quote = &mut ctx.accounts.quote;

    // INV-07, exclusive boundary: `now == expiry` is already expired.
    require!(now >= quote.expiry, VeilError::QuoteNotExpired);

    // Only live quotes expire. A terminal quote is already final, and letting
    // this run again would let a settled quote be relabelled.
    require!(
        matches!(quote.status, QuoteStatus::Created | QuoteStatus::Accepted),
        VeilError::InvalidQuoteStatus
    );

    quote.status = QuoteStatus::Expired;

    emit!(QuoteExpired {
        quote: quote.key(),
        expired_at: now,
    });

    Ok(())
}
