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

/// Escrow vault seed, **mirrored** from `veil_settlement::constants::VAULT_SEED`.
///
/// The hook recognises a settlement escrow vault structurally, by re-deriving
/// `["vault", token_account.owner, mint]` against the registry's registered
/// settlement program. That requires knowing the settlement program's seed.
///
/// It is duplicated rather than imported so the hook does not take a build
/// dependency on the settlement program — the hook must remain deployable and
/// auditable on its own. `tests/unit/seed_parity.rs` asserts the two constants
/// are byte-identical, so the duplication cannot silently drift.
pub const SETTLEMENT_VAULT_SEED: &[u8] = b"vault";

/// Number of extra accounts this hook requires beyond Token-2022's five fixed
/// `Execute` accounts: registry, source participant, destination participant.
pub const EXTRA_ACCOUNT_COUNT: usize = 3;

// ---------------------------------------------------------------------------
// Token-2022 `Execute` fixed account indices.
//
// Token-2022 always passes these five first, in this order. The indices are
// used to build seed configurations in the ExtraAccountMetaList, where a seed
// may reference another account positionally.
// ---------------------------------------------------------------------------
pub const IX_SOURCE_INDEX: u8 = 0;
pub const IX_MINT_INDEX: u8 = 1;
pub const IX_DESTINATION_INDEX: u8 = 2;
pub const IX_AUTHORITY_INDEX: u8 = 3;
pub const IX_VALIDATION_INDEX: u8 = 4;
/// First extra account: the registry.
pub const IX_REGISTRY_INDEX: u8 = 5;

/// Byte offset of the `owner` field inside a packed SPL token account.
///
/// Layout: `mint` (0..32), `owner` (32..64), `amount` (64..72), … This offset is
/// how the ExtraAccountMetaList derives a participant PDA from the *owner of a
/// token account* rather than from the signing authority — which matters,
/// because a delegate is not the owner.
pub const TOKEN_ACCOUNT_OWNER_OFFSET: u8 = 32;
pub const PUBKEY_LEN: u8 = 32;
