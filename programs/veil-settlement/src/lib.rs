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

pub mod constants;
pub mod error;
pub mod events;
pub mod instructions;
pub mod math;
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

    /// Buyer accepts the quote and funds the cash escrow.
    pub fn accept_quote(ctx: Context<AcceptQuote>) -> Result<()> {
        instructions::accept_quote::handle_accept_quote(ctx)
    }

    /// Seller withdraws an unaccepted quote and reclaims the escrowed bonds.
    pub fn cancel_quote<'info>(ctx: Context<'info, CancelQuote<'info>>) -> Result<()> {
        instructions::cancel_quote::handle_cancel_quote(ctx)
    }

    /// **Atomic delivery versus payment.** Both token transfers happen in this
    /// single instruction, so Solana's transaction atomicity guarantees the
    /// bond moves if and only if the cash moves (INV-01).
    pub fn settle_public<'info>(ctx: Context<'info, SettlePublic<'info>>) -> Result<()> {
        instructions::settle_public::handle_settle_public(ctx)
    }
}
