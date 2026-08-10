use anchor_lang::prelude::*;

#[event]
pub struct RegistryInitialized {
    pub registry: Pubkey,
    pub mint: Pubkey,
    pub admin: Pubkey,
}

#[event]
pub struct ParticipantApproved {
    pub registry: Pubkey,
    pub owner: Pubkey,
    pub expiry: i64,
    pub jurisdiction: [u8; 2],
}

#[event]
pub struct ParticipantRevoked {
    pub registry: Pubkey,
    pub owner: Pubkey,
    pub revoked_at: i64,
}

#[event]
pub struct RegistryPauseToggled {
    pub registry: Pubkey,
    pub admin: Pubkey,
    pub paused: bool,
}
