use anchor_lang::prelude::*;

/// Singleton protocol configuration. PDA: `["config"]`.
///
/// One per program deployment. It exists for three reasons:
///
/// 1. It names the admin, so authority is data rather than a hardcoded key.
/// 2. It carries `cluster_domain`, which is how an offchain-signed quote is
///    bound to *this cluster* (see `quote.rs` for why that matters).
/// 3. It gives us a pause switch, because a demo that cannot be stopped is a
///    demo that will embarrass you live on stage.
#[account]
#[derive(InitSpace, Debug)]
pub struct Config {
    /// Schema version of this account.
    pub version: u8,

    /// The only key allowed to pause the protocol or hand over admin.
    pub admin: Pubkey,

    /// Cluster / deployment domain separator.
    ///
    /// Set once at initialization from the cluster genesis hash. It is mixed
    /// into every `terms_hash`, so a quote signed for devnet produces a
    /// different hash on any other cluster and cannot be replayed there
    /// (INV-03). The program cannot read the genesis hash itself — there is no
    /// syscall for it — so it is supplied at init and thereafter immutable.
    pub cluster_domain: [u8; 32],

    /// When true, every state-changing instruction except unpause is refused.
    pub paused: bool,

    /// Monotonic counters. Demo telemetry only; nothing depends on them.
    pub quotes_created: u64,
    pub quotes_settled: u64,
    pub quotes_cancelled: u64,

    /// Canonical bump, stored at init and reused thereafter (INV-11). We never
    /// recompute a bump from caller input, because a caller can supply a
    /// non-canonical bump that still derives a valid-looking address.
    pub bump: u8,
}

impl Config {
    /// 8-byte Anchor discriminator + the derived struct size.
    pub const SPACE: usize = 8 + Self::INIT_SPACE;
}
