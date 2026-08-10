use anchor_lang::prelude::*;

#[error_code]
pub enum HookError {
    // -- Authorization (INV-04) -------------------------------------------
    #[msg("Signer is not the registry administrator")]
    NotRegistryAdmin,

    // -- Eligibility (INV-05) ---------------------------------------------
    #[msg("Participant has no eligibility record for this registry")]
    ParticipantNotRegistered,
    #[msg("Participant eligibility has been revoked")]
    ParticipantRevoked,
    #[msg("Participant eligibility has expired")]
    ParticipantExpired,
    #[msg("Registry is paused")]
    RegistryPaused,

    // -- Account integrity (INV-08, INV-11) -------------------------------
    #[msg("Supplied registry does not match the address derived for this mint")]
    RegistryMismatch,
    #[msg("Supplied participant record does not match the derived address")]
    ParticipantMismatch,
    #[msg("Account schema version is not supported by this program build")]
    UnsupportedSchemaVersion,

    // -- Input validation --------------------------------------------------
    #[msg("Expiry timestamp is in the past")]
    ExpiryInPast,
}
