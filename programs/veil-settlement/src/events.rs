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

#[event]
pub struct QuoteCancelled {
    pub quote: Pubkey,
    pub seller: Pubkey,
    pub bond_refunded: u64,
    pub cancelled_at: i64,
}
