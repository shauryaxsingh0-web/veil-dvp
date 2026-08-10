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
    #[msg("Source token account owner is not authorized to send this asset")]
    SourceNotAuthorized,
    #[msg("Destination token account owner is not authorized to receive this asset")]
    DestinationNotAuthorized,

    // -- Account integrity (INV-08, INV-11, INV-17) -----------------------
    #[msg("Supplied registry does not match the address derived for this mint")]
    RegistryMismatch,
    #[msg("Supplied participant record does not match the derived address")]
    ParticipantMismatch,
    #[msg("Account schema version is not supported by this program build")]
    UnsupportedSchemaVersion,
    #[msg("Token account could not be deserialized as a Token-2022 account")]
    InvalidTokenAccount,
    #[msg("Token account belongs to a different mint than the one being transferred")]
    TokenAccountMintMismatch,
    #[msg("Supplied mint does not match the mint this registry governs")]
    MintMismatch,
    #[msg("Extra account metas account is not the canonical address for this mint")]
    InvalidValidationAccount,
    #[msg("Supplied extra accounts do not match the ExtraAccountMetaList")]
    ExtraAccountResolutionFailed,

    // -- Non-bypassability (INV-16) ---------------------------------------
    #[msg("Hook was invoked outside of a Token-2022 transfer")]
    ProgramCalledOutsideOfTransfer,

    // -- Input validation --------------------------------------------------
    #[msg("Expiry timestamp is in the past")]
    ExpiryInPast,
}
