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
//! ## Milestone 2 — enforcement
//!
//! The policy is an **allowlist keyed on the owner of the token account**,
//! scoped per mint, with expiry and revocation. Both ends of every transfer
//! must be authorised.
//!
//! Escrow vaults belonging to the settlement program are recognised
//! *structurally* — see [`policy::is_settlement_vault`] — rather than by
//! whitelisting that program. The exemption is one-sided: the counterparty
//! must still be an approved participant, so an escrow can never deliver a
//! bond to an unauthorised wallet.
//!
//! ### Anchor 1.1.2 note
//!
//! Anchor's `#[interface]` macro (0.30-era, still all over the tutorials) does
//! **not exist** in Anchor 1.x. The supported way to answer an SPL interface
//! discriminator is `#[instruction(discriminator = ...)]`, which is what
//! `execute` below uses. Token-2022 CPIs in with the 8 bytes of
//! `hash("spl-transfer-hook-interface:execute")`, not Anchor's usual
//! `hash("global:execute")`, so without the override the call would never
//! dispatch.

pub mod constants;
pub mod error;
pub mod events;
pub mod instructions;
pub mod policy;
pub mod state;

use anchor_lang::prelude::*;
use spl_discriminator::SplDiscriminate;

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
    pub fn initialize_registry(
        ctx: Context<InitializeRegistry>,
        settlement_program: Pubkey,
    ) -> Result<()> {
        instructions::initialize_registry::handle_initialize_registry(ctx, settlement_program)
    }

    /// Write the `ExtraAccountMetaList` for this mint.
    ///
    /// Must be run before the mint's first transfer: Token-2022 resolves the
    /// hook's extra accounts from this account, and a transfer of a
    /// hook-enabled mint whose validation account is missing simply fails.
    pub fn initialize_extra_account_meta_list(
        ctx: Context<InitializeExtraAccountMetaList>,
    ) -> Result<()> {
        instructions::initialize_extra_account_meta_list::handle_initialize_extra_account_meta_list(
            ctx,
        )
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

    /// Halt or resume every transfer of the bond mint.
    pub fn set_registry_paused(ctx: Context<SetRegistryPaused>, paused: bool) -> Result<()> {
        instructions::set_registry_paused::handle_set_registry_paused(ctx, paused)
    }

    /// **The transfer hook.** Token-2022 CPIs into this on every transfer of
    /// the bond mint.
    ///
    /// The discriminator override is mandatory: Token-2022 sends the SPL
    /// interface discriminator, which is not the one Anchor would generate
    /// from the function name.
    #[instruction(discriminator = spl_transfer_hook_interface::instruction::ExecuteInstruction::SPL_DISCRIMINATOR_SLICE)]
    pub fn execute(ctx: Context<Execute>, amount: u64) -> Result<()> {
        instructions::execute::handle_execute(ctx, amount)
    }
}
