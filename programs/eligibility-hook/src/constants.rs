use anchor_lang::prelude::*;

/// Per-mint registry: `["registry", bond_mint]`
#[constant]
pub const REGISTRY_SEED: &[u8] = b"registry";

/// Per-wallet eligibility record: `["participant", registry, owner]`
#[constant]
pub const PARTICIPANT_SEED: &[u8] = b"participant";

/// Token-2022's account-discovery list: `["extra-account-metas", mint]`
///
/// This exact seed string is mandated by `spl-transfer-hook-interface`. It is
/// how a wallet or an aggregator that has never heard of Veil DvP can work out
/// which extra accounts to attach to a transfer of this mint. Used from
/// Milestone 2.
#[constant]
pub const EXTRA_ACCOUNT_METAS_SEED: &[u8] = b"extra-account-metas";

/// Registry schema version.
pub const REGISTRY_SCHEMA_VERSION: u8 = 1;

/// Participant schema version.
pub const PARTICIPANT_SCHEMA_VERSION: u8 = 1;

/// Sentinel meaning "this participant's approval does not expire".
pub const NO_EXPIRY: i64 = 0;
