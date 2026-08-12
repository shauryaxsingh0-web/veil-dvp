//! # Veil DvP — settlement program
//!
//! Atomic delivery-versus-payment for mock tokenized financial assets on
//! Solana. **Educational devnet prototype. Unaudited. Mock assets only.**
//!
//! The product rule this program enforces:
//!
//! > the buyer receives the bond **if and only if** the seller receives payment
//!
//! Both token transfers are emitted as CPIs from a *single instruction*. Solana
//! commits a transaction atomically — if anything in it returns an error, every
//! account write is discarded — so there is no state in which one leg has
//! landed and the other has not.
//!
//! Security invariants are documented in `docs/SECURITY_INVARIANTS.md` and
//! referenced from the enforcing code as `// INV-xx`.

pub mod confidential_binding;
pub mod constants;
pub mod error;
pub mod events;
pub mod instructions;
pub mod math;
pub mod rfq;
pub mod state;
pub mod token_cpi;

use anchor_lang::prelude::*;

pub use constants::*;
pub use error::*;
pub use events::*;
pub use instructions::*;
pub use state::*;

declare_id!("Bc5EE7Ctgi6xL3y4xTUwaDCBWsBTHKCJmaJx3c2jj6Jd");

#[program]
pub mod veil_settlement {
    use super::*;

    /// Create the singleton protocol config. Run once per deployment.
    pub fn initialize_config(
        ctx: Context<InitializeConfig>,
        cluster_domain: [u8; 32],
    ) -> Result<()> {
        instructions::initialize_config::handle_initialize_config(ctx, cluster_domain)
    }

    /// Admin-only emergency stop.
    pub fn set_paused(ctx: Context<SetPaused>, paused: bool) -> Result<()> {
        instructions::set_paused::handle_set_paused(ctx, paused)
    }

    /// Seller publishes an OTC quote and funds the bond escrow.
    ///
    /// **The manual / demo path.** Terms are bound by the transaction the
    /// seller signs. For the offchain-RFQ path with a standalone verifiable
    /// signature, see `create_quote_signed`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_quote<'info>(
        ctx: Context<'info, CreateQuote<'info>>,
        quote_id: [u8; 32],
        buyer: Pubkey,
        bond_amount: u64,
        cash_amount: u64,
        expiry: i64,
        settlement_mode: SettlementMode,
    ) -> Result<()> {
        instructions::create_quote::handle_create_quote(
            ctx,
            quote_id,
            buyer,
            bond_amount,
            cash_amount,
            expiry,
            settlement_mode,
        )
    }

    /// Create a **confidential-cash** quote (M4).
    ///
    /// The cash amount is committed to as an ElGamal ciphertext rather than
    /// stored in the clear. Settles via `settle_confidential`.
    pub fn create_quote_confidential<'info>(
        ctx: Context<'info, CreateQuote<'info>>,
        quote_id: [u8; 32],
        buyer: Pubkey,
        bond_amount: u64,
        cash_commitment: [u8; 64],
        expiry: i64,
    ) -> Result<()> {
        instructions::create_quote::handle_create_quote_confidential(
            ctx,
            quote_id,
            buyer,
            bond_amount,
            cash_commitment,
            expiry,
        )
    }

    /// Create a quote from an **offchain, seller-signed RFQ** (M3).
    ///
    /// Requires an Ed25519 precompile instruction immediately before this one,
    /// verifying the seller's signature over the terms hash. The direct
    /// `create_quote` above remains available as the manual/demo path.
    #[allow(clippy::too_many_arguments)]
    pub fn create_quote_signed<'info>(
        ctx: Context<'info, CreateQuoteSigned<'info>>,
        quote_id: [u8; 32],
        buyer: Pubkey,
        bond_amount: u64,
        cash_amount: u64,
        expiry: i64,
        settlement_mode: SettlementMode,
    ) -> Result<()> {
        instructions::create_quote_signed::handle_create_quote_signed(
            ctx,
            quote_id,
            buyer,
            bond_amount,
            cash_amount,
            expiry,
            settlement_mode,
        )
    }

    /// Buyer accepts the quote and funds the cash escrow.
    pub fn accept_quote(ctx: Context<AcceptQuote>) -> Result<()> {
        instructions::accept_quote::handle_accept_quote(ctx)
    }

    /// Make the cash vault a confidential account, and fund it (M4).
    ///
    /// Four Token-2022 instructions the quote PDA has to authorise — reallocate,
    /// configure, deposit, apply — plus the buyer's public escrow transfer. This
    /// is where the custody split is created: the PDA stays the token authority,
    /// the buyer's ElGamal key becomes the vault's encryption key, and the
    /// program never touches secret material.
    pub fn prepare_confidential_escrow<'info>(
        ctx: Context<'info, PrepareConfidentialEscrow<'info>>,
        args: ConfidentialEscrowArgs,
    ) -> Result<()> {
        instructions::prepare_confidential_escrow::handle_prepare_confidential_escrow(ctx, args)
    }

    /// Recover the buyer's unspent confidential cash from a terminal quote (M4).
    ///
    /// Withdraws the entire remaining confidential balance to public form,
    /// zeroes the balance ciphertext so the vault can ever be closed, and sends
    /// the proceeds to a buyer-owned account. All three steps are program-signed
    /// CPIs because the vault's owner is the quote PDA.
    ///
    /// Without this a settled confidential quote is settleable but not
    /// terminable — see the module docs.
    pub fn withdraw_confidential_escrow<'info>(
        ctx: Context<'info, WithdrawConfidentialEscrow<'info>>,
        args: ConfidentialWithdrawArgs,
    ) -> Result<()> {
        instructions::withdraw_confidential_escrow::handle_withdraw_confidential_escrow(ctx, args)
    }

    /// Seller withdraws an unaccepted quote and reclaims the escrowed bonds.
    pub fn cancel_quote<'info>(ctx: Context<'info, CancelQuote<'info>>) -> Result<()> {
        instructions::cancel_quote::handle_cancel_quote(ctx)
    }

    /// Mark an expired quote terminal. Permissionless, moves no tokens, and
    /// therefore always succeeds — see `expire_quote.rs` for why that matters.
    pub fn expire_quote(ctx: Context<ExpireQuote>) -> Result<()> {
        instructions::expire_quote::handle_expire_quote(ctx)
    }

    /// Withdraw your own escrow from a terminal quote and close the vault.
    pub fn reclaim_escrow<'info>(ctx: Context<'info, ReclaimEscrow<'info>>) -> Result<()> {
        instructions::reclaim_escrow::handle_reclaim_escrow(ctx)
    }

    /// Admin-only: relocate an escrow the compliance policy will not let its
    /// owner reclaim, so the quote can terminate. Grants the admin no claim.
    pub fn quarantine_escrow<'info>(
        ctx: Context<'info, QuarantineEscrow<'info>>,
        beneficiary: Pubkey,
    ) -> Result<()> {
        instructions::quarantine_escrow::handle_quarantine_escrow(ctx, beneficiary)
    }

    /// Beneficiary-only: withdraw quarantined assets. Still subject to the
    /// transfer hook.
    pub fn release_quarantine<'info>(ctx: Context<'info, ReleaseQuarantine<'info>>) -> Result<()> {
        instructions::release_quarantine::handle_release_quarantine(ctx)
    }

    /// Close a terminal quote whose vaults are already closed, returning rent.
    pub fn close_quote(ctx: Context<CloseQuote>) -> Result<()> {
        instructions::close_quote::handle_close_quote(ctx)
    }

    /// **Atomic delivery versus payment.** Both token transfers happen in this
    /// single instruction, so Solana's transaction atomicity guarantees the
    /// bond moves if and only if the cash moves (INV-01).
    pub fn settle_public<'info>(ctx: Context<'info, SettlePublic<'info>>) -> Result<()> {
        instructions::settle_public::handle_settle_public(ctx)
    }

    /// **Atomic delivery versus payment, with a confidential cash leg.**
    ///
    /// The bond moves publicly (the eligibility hook must be able to see it);
    /// the cash moves as a Token-2022 confidential transfer consuming three
    /// pre-verified proof contexts. Both in this one instruction, so the same
    /// atomicity argument as `settle_public` applies (INV-01).
    ///
    /// The buyer holds the cash vault's confidential keys and generates the
    /// proofs; the quote PDA is the token authority and this program signs for
    /// it. The program never holds secret key material — see
    /// `docs/PRIVACY_MODEL.md`.
    pub fn settle_confidential<'info>(
        ctx: Context<'info, SettleConfidential<'info>>,
        args: ConfidentialTransferArgs,
    ) -> Result<()> {
        instructions::settle_confidential::handle_settle_confidential(ctx, args)
    }
}
