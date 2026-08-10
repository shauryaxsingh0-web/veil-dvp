use anchor_lang::prelude::*;

/// Auditable events.
///
/// Events are the protocol's receipt layer: an indexer, the frontend or an
/// auditor can reconstruct what happened without replaying every transaction.
/// Note what is deliberately *absent* from `SettlementExecuted` in confidential
/// mode — the cash amount. Emitting it would defeat the entire point of the
/// confidential leg, so the event carries the ciphertext commitment instead.
#[event]
pub struct ConfigInitialized {
    pub admin: Pubkey,
    pub cluster_domain: [u8; 32],
    pub version: u8,
}

#[event]
pub struct PauseToggled {
    pub admin: Pubkey,
    pub paused: bool,
}
