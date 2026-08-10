use anchor_lang::prelude::*;

// ---------------------------------------------------------------------------
// PDA seeds
//
// Every seed is a distinct byte string. Two different account types must never
// be derivable from the same seed set, or an attacker could pass account A
// where account B is expected (INV-11).
// ---------------------------------------------------------------------------

/// Singleton protocol configuration: `["config"]`
#[constant]
pub const CONFIG_SEED: &[u8] = b"config";

/// Quote account: `["quote", seller, quote_id]`
///
/// Seeding by `(seller, quote_id)` is what makes a duplicate nonce impossible:
/// creating a second quote with the same pair targets an address that already
/// holds an account, and account creation fails (INV-06).
#[constant]
pub const QUOTE_SEED: &[u8] = b"quote";

/// Per-quote escrow vault: `["vault", quote, mint]`
#[constant]
pub const VAULT_SEED: &[u8] = b"vault";

// ---------------------------------------------------------------------------
// Domain separation
// ---------------------------------------------------------------------------

/// Prefix for every `terms_hash` preimage.
///
/// Purpose: a hash produced by this protocol can never collide with a hash
/// produced by some other protocol that happens to hash similar-looking fields,
/// and bumping the suffix invalidates every previously signed quote at once.
pub const TERMS_DOMAIN: &[u8] = b"veil-dvp:quote:v1";

/// Schema version written into every `Quote`. Bump on any layout change so old
/// accounts are detectably stale rather than silently misread.
pub const QUOTE_SCHEMA_VERSION: u8 = 1;

/// Config schema version.
pub const CONFIG_SCHEMA_VERSION: u8 = 1;

// ---------------------------------------------------------------------------
// Economic bounds
//
// These are sanity rails for a demo, not risk limits. They exist so that a
// fat-fingered or hostile input fails fast with a clear error instead of
// producing an absurd quote.
// ---------------------------------------------------------------------------

/// A quote may not be created with an expiry further out than this.
pub const MAX_QUOTE_TTL_SECONDS: i64 = 60 * 60 * 24 * 7; // 7 days

/// A quote must be valid for at least this long, otherwise it is unacceptable
/// in practice and is almost certainly a mistake.
pub const MIN_QUOTE_TTL_SECONDS: i64 = 30;
