use anchor_lang::prelude::*;

/// Auditable events — the protocol's receipt layer.
///
/// An indexer, the frontend or an auditor can reconstruct what happened without
/// replaying every transaction. Note what is deliberately *absent* from
/// `SettlementExecuted` in confidential mode: the cash amount. Emitting it would
/// defeat the entire point of the confidential leg, so that path will carry the
/// ciphertext commitment instead.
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

#[event]
pub struct QuoteCreated {
    pub quote: Pubkey,
    pub quote_id: [u8; 32],
    pub seller: Pubkey,
    pub buyer: Pubkey,
    pub bond_mint: Pubkey,
    pub cash_mint: Pubkey,
    pub bond_amount: u64,
    pub cash_amount: u64,
    pub expiry: i64,
    pub terms_hash: [u8; 32],
}

#[event]
pub struct QuoteAccepted {
    pub quote: Pubkey,
    pub buyer: Pubkey,
    pub cash_amount: u64,
    pub accepted_at: i64,
}

/// The receipt for a completed delivery-versus-payment.
///
/// `terms_hash` is included so a receipt can be verified against the quote a
/// counterparty thought they agreed to, without trusting the indexer.
#[event]
pub struct SettlementExecuted {
    pub quote: Pubkey,
    pub seller: Pubkey,
    pub buyer: Pubkey,
    pub bond_mint: Pubkey,
    pub cash_mint: Pubkey,
    pub bond_amount: u64,
    pub cash_amount: u64,
    pub settled_at: i64,
    pub terms_hash: [u8; 32],
}

/// Emitted by `settle_confidential`.
///
/// Deliberately carries `cash_commitment` and NOT a cash amount: an event is as
/// public as any other transaction data, so emitting the plaintext would hand
/// back exactly what the confidential leg exists to hide.
#[event]
pub struct ConfidentialSettlementExecuted {
    pub quote: Pubkey,
    pub seller: Pubkey,
    pub buyer: Pubkey,
    pub bond_mint: Pubkey,
    pub cash_mint: Pubkey,
    /// The bond leg is public in this design, so its amount is too.
    pub bond_amount: u64,
    /// ElGamal ciphertext committing to the agreed cash amount.
    pub cash_commitment: [u8; 64],
    pub settled_at: i64,
    pub terms_hash: [u8; 32],
}

/// The cash vault became a confidential account and was funded.
///
/// `escrow_amount` is here because Token-2022's `Deposit` already put it in the
/// transaction in the clear — omitting it would hide nothing. The **price** is
/// not here and must never be: it exists only as `quote.cash_commitment`.
#[event]
pub struct ConfidentialEscrowPrepared {
    pub quote: Pubkey,
    pub buyer: Pubkey,
    pub cash_mint: Pubkey,
    pub cash_vault: Pubkey,
    /// Public by construction — the envelope, not the payment.
    pub escrow_amount: u64,
    pub prepared_at: i64,
}

/// The buyer's unspent confidential cash left the vault.
///
/// `amount` is the **residual**, never the price, and it is already public:
/// Token-2022's `Withdraw` takes a plaintext `u64` because the whole point is
/// to leave the confidential domain.
#[event]
pub struct ConfidentialEscrowWithdrawn {
    pub quote: Pubkey,
    pub buyer: Pubkey,
    pub cash_mint: Pubkey,
    pub cash_vault: Pubkey,
    pub destination: Pubkey,
    pub amount: u64,
    pub withdrawn_at: i64,
}

#[event]
pub struct QuoteCancelled {
    pub quote: Pubkey,
    pub seller: Pubkey,
    pub bond_refunded: u64,
    pub cancelled_at: i64,
}

#[event]
pub struct QuoteExpired {
    pub quote: Pubkey,
    pub expired_at: i64,
}

#[event]
pub struct EscrowReclaimed {
    pub quote: Pubkey,
    pub claimant: Pubkey,
    pub mint: Pubkey,
    pub amount: u64,
}

/// Emitted when a stranded escrow is moved to quarantine.
///
/// Deliberately records the beneficiary, because the whole point of quarantine
/// is that the assets remain the beneficiary's claim and the administrator
/// never acquires one.
#[event]
pub struct EscrowQuarantined {
    pub quote: Pubkey,
    pub beneficiary: Pubkey,
    pub mint: Pubkey,
    pub amount: u64,
    pub quarantined_at: i64,
}

#[event]
pub struct QuarantineReleased {
    pub beneficiary: Pubkey,
    pub mint: Pubkey,
    pub amount: u64,
}

#[event]
pub struct QuoteClosed {
    pub quote: Pubkey,
    pub seller: Pubkey,
}
