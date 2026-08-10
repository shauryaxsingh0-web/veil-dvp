use anchor_lang::prelude::*;

use crate::{
    constants::*,
    error::HookError,
    events::ParticipantRevoked,
    state::{Participant, ParticipantStatus, Registry},
};

#[derive(Accounts)]
pub struct RevokeParticipant<'info> {
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [REGISTRY_SEED, registry.mint.as_ref()],
        bump = registry.bump,                                   // INV-11
        constraint = registry.admin == admin.key() @ HookError::NotRegistryAdmin, // INV-04
    )]
    pub registry: Account<'info, Registry>,

    /// Re-derived from `(registry, participant.owner)`. A caller cannot point
    /// this at some other participant's record, because the seeds come from the
    /// record's own `owner` field, not from an argument (INV-11).
    #[account(
        mut,
        seeds = [PARTICIPANT_SEED, registry.key().as_ref(), participant.owner.as_ref()],
        bump = participant.bump,
        constraint = participant.registry == registry.key() @ HookError::ParticipantMismatch,
    )]
    pub participant: Account<'info, Participant>,
}

pub fn handle_revoke_participant(ctx: Context<RevokeParticipant>) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let participant = &mut ctx.accounts.participant;

    let was_approved = participant.status == ParticipantStatus::Approved;

    // The record is kept, not closed. A revoked wallet must stay
    // distinguishable from one that was never registered.
    participant.status = ParticipantStatus::Revoked;
    participant.updated_at = now;

    if was_approved {
        let registry = &mut ctx.accounts.registry;
        registry.approved_count = registry.approved_count.saturating_sub(1);
        registry.revoked_count = registry.revoked_count.saturating_add(1);
    }

    emit!(ParticipantRevoked {
        registry: participant.registry,
        owner: participant.owner,
        revoked_at: now,
    });

    Ok(())
}
