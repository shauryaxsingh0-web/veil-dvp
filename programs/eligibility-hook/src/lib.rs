//! # Veil DvP — eligibility hook
//!
//! A Token-2022 **transfer hook**: a program the token program calls, via CPI,
//! on every transfer of a mint carrying the `TransferHook` extension. The hook
//! may inspect the transfer and **fail** it. It cannot move, mint or redirect
//! tokens — it is a veto, not a custodian (INV-05, INV-14).
//!
//! Analogy: the token program is the settlement clerk who actually moves the
//! certificate. This program is the compliance officer standing next to them
//! who can say "stop". The compliance officer never touches the certificate.
//!
//! **Educational devnet prototype. Unaudited. The "eligibility" here is a demo
//! registry, not KYC, and confers no legal status whatsoever.**
//!
//! Milestone 0 ships the registry and its administration. The `execute`
//! entrypoint that Token-2022 actually calls arrives in Milestone 2 — it is
//! deliberately absent rather than stubbed to return `Ok`, because a hook that
//! always approves is worse than no hook at all.

pub mod constants;
pub mod error;
pub mod events;
pub mod instructions;
pub mod state;

use anchor_lang::prelude::*;

pub use constants::*;
pub use error::*;
pub use events::*;
pub use instructions::*;
pub use state::*;

declare_id!("Bn2RkCrgNpEQMavpvk8CwXw7NRX4wEgccUtQDJxAYHFV");

#[program]
pub mod eligibility_hook {
    use super::*;

    /// Create the per-mint eligibility registry.
    pub fn initialize_registry(ctx: Context<InitializeRegistry>) -> Result<()> {
        instructions::initialize_registry::handle_initialize_registry(ctx)
    }

    /// Approve a demo participant, optionally with an expiry.
    ///
    /// `expiry == 0` means "no expiry". Any other value is a unix timestamp
    /// after which the participant is treated as ineligible.
    pub fn approve_participant(
        ctx: Context<ApproveParticipant>,
        owner: Pubkey,
        expiry: i64,
        jurisdiction: [u8; 2],
    ) -> Result<()> {
        instructions::approve_participant::handle_approve_participant(
            ctx,
            owner,
            expiry,
            jurisdiction,
        )
    }

    /// Revoke a demo participant. The record is kept, not deleted, so that the
    /// revocation itself is auditable.
    pub fn revoke_participant(ctx: Context<RevokeParticipant>) -> Result<()> {
        instructions::revoke_participant::handle_revoke_participant(ctx)
    }
}
