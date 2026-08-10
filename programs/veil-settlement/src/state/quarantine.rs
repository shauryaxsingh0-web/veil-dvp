use anchor_lang::prelude::*;

/// A holding record for escrowed assets that could not be returned to their
/// owner because the eligibility policy refused the transfer.
///
/// PDA: `["quarantine", mint, beneficiary]`.
///
/// ## What this is for
///
/// A restricted security creates a genuine deadlock. If the seller escrows
/// bonds and is then revoked, the refund leg of `cancel_quote` targets the
/// seller's wallet — and the transfer hook correctly refuses it. The bonds
/// would sit inside the quote's escrow forever, and the quote could never be
/// closed or its rent recovered.
///
/// Quarantine breaks the deadlock **without breaking compliance**. The assets
/// move from the quote's escrow into an account derived from
/// `(mint, beneficiary)`, the quote reaches a terminal state, and its rent is
/// recoverable. The assets themselves stay exactly where they belong
/// economically: the beneficiary's claim, retrievable the moment the
/// beneficiary is eligible again.
///
/// ## Why this is not an administrator backdoor
///
/// Three properties, each enforced by a constraint rather than by convention:
///
/// 1. **The administrator cannot choose the beneficiary.** It is derived from
///    the quote — seller for the bond vault, buyer for the cash vault — and the
///    instruction rejects any other value.
/// 2. **The administrator cannot choose the destination.** The quarantine vault
///    is a PDA of `(quarantine, mint)`; there is no free account parameter.
/// 3. **The administrator cannot withdraw.** `release_quarantine` requires the
///    beneficiary's signature, and the destination must be an account the
///    beneficiary owns.
///
/// The administrator's only power is to *relocate* assets from one place the
/// beneficiary cannot currently reach to another place the beneficiary cannot
/// currently reach. That is deliberately unexciting.
///
/// ## What quarantine does not do
///
/// It does **not** hand a restricted security to an ineligible holder. A
/// permanently revoked seller never gets the bonds back, and that is the
/// correct behaviour for a compliance-controlled asset — the alternative would
/// be a compliance system with an override, which is not a compliance system.
#[account]
#[derive(InitSpace, Debug)]
pub struct Quarantine {
    pub version: u8,
    /// The only key that can ever withdraw from this quarantine.
    pub beneficiary: Pubkey,
    pub mint: Pubkey,
    /// Running total moved in. Telemetry — the authoritative balance is the
    /// quarantine vault's token balance.
    pub total_quarantined: u64,
    pub created_at: i64,
    pub updated_at: i64,
    pub bump: u8,
}

impl Quarantine {
    pub const SPACE: usize = 8 + Self::INIT_SPACE;
}
