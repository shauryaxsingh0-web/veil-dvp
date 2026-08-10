use anchor_lang::prelude::*;

use crate::{
    constants::*,
    error::HookError,
    events::ParticipantApproved,
    state::{Participant, ParticipantStatus, Registry},
};

#[derive(Accounts)]
#[instruction(owner: Pubkey)]
pub struct ApproveParticipant<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [REGISTRY_SEED, registry.mint.as_ref()],
        bump = registry.bump,                                   // INV-11
        constraint = registry.admin == admin.key() @ HookError::NotRegistryAdmin, // INV-04
    )]
    pub registry: Account<'info, Registry>,

    /// `init_if_needed` so approve is idempotent: re-approving a previously
    /// revoked wallet reuses the existing record and keeps its history, rather
    /// than failing or silently creating a second record at another address.
    #[account(
        init_if_needed,
        payer = admin,
        space = Participant::SPACE,
        seeds = [PARTICIPANT_SEED, registry.key().as_ref(), owner.as_ref()],
        bump
    )]
    pub participant: Account<'info, Participant>,

    pub system_program: Program<'info, System>,
}

pub fn handle_approve_participant(
    ctx: Context<ApproveParticipant>,
    owner: Pubkey,
    expiry: i64,
    jurisdiction: [u8; 2],
) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;

    // An already-expired approval is never what the caller meant.
    require!(expiry == NO_EXPIRY || expiry > now, HookError::ExpiryInPast);

    let participant = &mut ctx.accounts.participant;
    let was_new = participant.owner == Pubkey::default();

    participant.version = PARTICIPANT_SCHEMA_VERSION;
    participant.registry = ctx.accounts.registry.key();
    participant.owner = owner;
    participant.status = ParticipantStatus::Approved;
    participant.expiry = expiry;
    participant.jurisdiction = jurisdiction;
    if was_new {
        participant.approved_at = now;
    }
    participant.updated_at = now;
    participant.bump = ctx.bumps.participant; // INV-11

    if was_new {
        let registry = &mut ctx.accounts.registry;
        registry.approved_count = registry
            .approved_count
            .checked_add(1)
            .ok_or(error!(HookError::UnsupportedSchemaVersion))?;
    }

    emit!(ParticipantApproved {
        registry: participant.registry,
        owner,
        expiry,
        jurisdiction,
    });

    Ok(())
}
