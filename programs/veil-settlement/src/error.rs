use anchor_lang::prelude::*;

/// Every failure mode the settlement program can produce.
///
/// Each variant names the security invariant it defends so a failing test can be
/// traced straight back to `docs/SECURITY_INVARIANTS.md`.
#[error_code]
pub enum VeilError {
    // -- Configuration -----------------------------------------------------
    #[msg("Protocol is paused")]
    ProtocolPaused,
    #[msg("Account schema version is not supported by this program build")]
    UnsupportedSchemaVersion,

    // -- Authorization (INV-04) -------------------------------------------
    #[msg("Signer is not the protocol admin")]
    NotAdmin,
    #[msg("Signer is not the seller bound to this quote")]
    NotSeller,
    #[msg("Signer is not the buyer bound to this quote")]
    NotBuyer,

    // -- Quote lifecycle (INV-06, INV-07) ---------------------------------
    #[msg("Quote is not in the required status for this operation")]
    InvalidQuoteStatus,
    #[msg("Quote has expired")]
    QuoteExpired,
    #[msg("Quote has not yet expired")]
    QuoteNotExpired,
    #[msg("Quote expiry is in the past")]
    ExpiryInPast,
    #[msg("Quote lifetime is shorter than the minimum allowed")]
    ExpiryTooSoon,
    #[msg("Quote lifetime is longer than the maximum allowed")]
    ExpiryTooDistant,
    #[msg("Quote is already bound to a different buyer")]
    BuyerAlreadyBound,
    #[msg("Quote is not in a terminal state")]
    QuoteNotTerminal,
    #[msg("Signer did not fund this vault and cannot reclaim it")]
    NotVaultFunder,
    #[msg("Escrow vaults must be emptied and closed before the quote can be closed")]
    VaultStillOpen,
    #[msg("Vault holds no balance to quarantine")]
    NothingToQuarantine,
    #[msg("Signer is not the beneficiary of this quarantine")]
    NotQuarantineBeneficiary,
    #[msg("Quarantine holds no balance")]
    QuarantineEmpty,
    #[msg("Beneficiary does not match the party that funded this vault")]
    WrongBeneficiary,

    // -- Offchain RFQ signature (INV-03, INV-21) --------------------------
    #[msg("Instructions sysvar account is not the canonical one")]
    InvalidInstructionsSysvar,
    #[msg("No Ed25519 verification instruction immediately precedes this one")]
    MissingSignatureVerification,
    #[msg("Preceding instruction is not the native Ed25519 program")]
    WrongSignatureVerificationProgram,
    #[msg("Ed25519 instruction must verify exactly one signature")]
    ExpectedExactlyOneSignature,
    #[msg("Ed25519 instruction references data in another instruction")]
    SignatureNotSelfContained,
    #[msg("Ed25519 instruction data is malformed or non-canonical")]
    SignatureVerificationMalformed,
    #[msg("Signed public key is not the seller")]
    SignatureSignerMismatch,
    #[msg("Signed message does not equal the quote terms hash")]
    SignatureMessageMismatch,

    // -- Terms binding (INV-03) -------------------------------------------
    #[msg("Recomputed terms hash does not match the hash stored on the quote")]
    TermsHashMismatch,
    #[msg("Bond amount must be greater than zero")]
    ZeroBondAmount,
    #[msg("Cash amount must be greater than zero for a public settlement")]
    ZeroCashAmount,
    #[msg("Seller and buyer must be different accounts")]
    SelfDealing,
    #[msg("Bond mint and cash mint must be different")]
    IdenticalMints,

    // -- Substitution / destination (INV-08, INV-09) ----------------------
    #[msg("Supplied mint does not match the mint bound to the quote")]
    MintMismatch,
    #[msg("Supplied token account does not match the expected derived address")]
    TokenAccountMismatch,
    #[msg("Supplied token program is not the expected Token-2022 program")]
    InvalidTokenProgram,
    #[msg("Token account owner does not match the expected authority")]
    TokenAccountOwnerMismatch,
    #[msg("Vault does not match the address derived from this quote")]
    VaultMismatch,
    #[msg("Vault balance does not cover the amount bound to the quote")]
    VaultUnderfunded,

    // -- Arithmetic (INV-10) ----------------------------------------------
    #[msg("Checked arithmetic overflowed or underflowed")]
    MathOverflow,

    // -- Token CPI / transfer hook (INV-05, INV-16) -----------------------
    #[msg("Failed to build the Token-2022 transfer instruction")]
    TokenCpiFailed,
    #[msg("Mint requires a transfer hook but the hook accounts were not supplied")]
    TransferHookAccountsMissing,

    // -- Confidential settlement (INV-12) ---------------------------------
    #[msg("Settlement mode does not permit this instruction")]
    WrongSettlementMode,
    #[msg("Proof context account does not bind the expected source or destination")]
    ProofContextMismatch,
    #[msg("Proof context account authority is not the expected signer")]
    ProofContextAuthorityMismatch,
    #[msg("Confidential settlement is not implemented in this build")]
    ConfidentialNotImplemented,
    #[msg("Proof context account is not owned by the ZK ElGamal Proof program")]
    InvalidProofContextOwner,
    #[msg("Proof context account holds a different proof type than required")]
    InvalidProofContextType,
    #[msg("Proof context account is shorter than its declared proof type")]
    InvalidProofContextLength,
    #[msg("Proof was generated for a different confidential source account")]
    ProofContextSourceMismatch,
    #[msg("Proof was generated for a different confidential destination account")]
    ProofContextDestinationMismatch,
    #[msg("Token account is not configured for confidential transfers")]
    NotAConfidentialAccount,
    #[msg("The confidential cash transfer was rejected by Token-2022")]
    ConfidentialTransferFailed,
    #[msg("A confidential quote must carry a non-zero cash commitment")]
    MissingCashCommitment,
    #[msg("A confidential quote must not carry a plaintext cash amount")]
    CashAmountNotConfidential,
    #[msg("A public quote must not carry a cash commitment")]
    UnexpectedCashCommitment,
    #[msg("The cash vault is already configured for confidential transfers")]
    ConfidentialEscrowAlreadyPrepared,
    #[msg("Preparing the confidential cash escrow was rejected by Token-2022")]
    ConfidentialEscrowFailed,
    #[msg("The cash vault has an unapplied pending confidential balance")]
    ConfidentialPendingBalanceNotApplied,
    #[msg("Withdrawing the confidential cash residual was rejected by Token-2022")]
    ConfidentialWithdrawFailed,
    #[msg("Vault still holds a confidential balance — call withdraw_confidential_escrow first")]
    ConfidentialBalanceMustBeWithdrawnFirst,

    // -- INV-22: exact confidential payment binding ------------------------
    #[msg("A compressed curve point in the proof data is invalid")]
    InvalidCurvePoint,
    #[msg("The grouped transfer ciphertext is malformed or truncated")]
    MalformedGroupedCiphertext,
    #[msg("Amount-binding proof is for a different confidential source key")]
    AmountBindingSourceKeyMismatch,
    #[msg("Amount-binding proof is for a different confidential destination key")]
    AmountBindingDestinationKeyMismatch,
    #[msg("Amount-binding proof does not match this quote's cash commitment")]
    AmountBindingCommitmentMismatch,
    #[msg("Amount-binding proof does not match the transfer being submitted")]
    AmountBindingTransferMismatch,
}
