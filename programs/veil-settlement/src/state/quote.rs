use anchor_lang::prelude::*;
use solana_sha256_hasher::hashv;

use crate::constants::TERMS_DOMAIN;

/// Where a quote is in its lifecycle.
///
/// ```text
/// Created ──accept──> Accepted ──settle──> Settled
///    │                    │
///    ├──cancel──> Cancelled
///    │                    │
///    └────────expire──────┴──> Expired
/// ```
///
/// `Settled`, `Cancelled` and `Expired` are terminal. Nothing leaves a terminal
/// state, which is the structural half of INV-06 (a quote settles at most once).
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, Debug, InitSpace)]
pub enum QuoteStatus {
    Created,
    Accepted,
    Settled,
    Cancelled,
    Expired,
}

impl QuoteStatus {
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Settled | Self::Cancelled | Self::Expired)
    }
}

/// How the cash leg is settled.
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, Debug, InitSpace)]
pub enum SettlementMode {
    /// Both legs are ordinary Token-2022 transfers. Amounts are public.
    Public,
    /// Bond leg public, cash leg via the Token-2022 confidential-transfer
    /// extension. The cash amount is an ElGamal ciphertext, not a number.
    ConfidentialCash,
}

/// An OTC delivery-versus-payment quote. PDA: `["quote", seller, quote_id]`.
#[account]
#[derive(InitSpace, Debug)]
pub struct Quote {
    pub version: u8,

    /// Seller-chosen nonce. Part of the PDA seeds, so `(seller, quote_id)` is
    /// unique by construction: a duplicate nonce targets an existing address
    /// and account creation fails. No separate replay table is needed.
    pub quote_id: [u8; 32],

    pub seller: Pubkey,
    /// Bound at creation in the MVP. `Pubkey::default()` is reserved for the
    /// future "open quote" case and is rejected on the settle path.
    pub buyer: Pubkey,

    pub bond_mint: Pubkey,
    pub cash_mint: Pubkey,

    /// Whole bonds. The bond mint has 0 decimals, so this is a plain count.
    pub bond_amount: u64,

    /// Cash in base units (6 decimals). Zero when `settlement_mode` is
    /// `ConfidentialCash` — in that case the amount lives in `cash_commitment`
    /// and this field carries no information.
    pub cash_amount: u64,

    /// ElGamal ciphertext committing to the cash amount, when confidential.
    /// All-zero otherwise. 64 bytes = 32-byte commitment + 32-byte handle.
    pub cash_commitment: [u8; 64],

    /// Unix seconds. Exclusive: `now >= expiry` is already expired (INV-07).
    pub expiry: i64,
    pub created_at: i64,

    pub status: QuoteStatus,
    pub settlement_mode: SettlementMode,

    /// The economic fingerprint of this quote. See `compute_terms_hash`.
    pub terms_hash: [u8; 32],

    pub bump: u8,
}

impl Quote {
    pub const SPACE: usize = 8 + Self::INIT_SPACE;
}

/// Everything that is economically load-bearing about a quote.
///
/// This struct exists so the hash preimage is defined in exactly one place. If
/// a field is added to `Quote` and it changes what the trade *is*, it must be
/// added here too, and `TERMS_DOMAIN` must be version-bumped.
pub struct TermsInput<'a> {
    pub program_id: &'a Pubkey,
    pub cluster_domain: &'a [u8; 32],
    pub quote_id: &'a [u8; 32],
    pub seller: &'a Pubkey,
    pub buyer: &'a Pubkey,
    pub bond_mint: &'a Pubkey,
    pub cash_mint: &'a Pubkey,
    pub bond_amount: u64,
    pub cash_amount: u64,
    pub cash_commitment: &'a [u8; 64],
    pub expiry: i64,
    pub settlement_mode: SettlementMode,
}

/// SHA-256 over a domain-separated encoding of every economic term (INV-03).
///
/// **Why this is injective without length prefixes:** every field after the
/// constant domain string is fixed-width (32, 8 or 1 bytes). A fixed-width
/// concatenation cannot be re-partitioned, so two different term sets cannot
/// produce the same preimage. If a variable-length field is ever added, it must
/// be length-prefixed or this property is lost.
///
/// **What each component buys us:**
/// - `TERMS_DOMAIN`  — no collision with another protocol's hashes; bumping the
///   version string invalidates every outstanding signed quote at once.
/// - `program_id`    — a quote is valid for one program deployment only.
/// - `cluster_domain`— a quote signed for devnet is meaningless on mainnet.
/// - `quote_id`      — nonce; makes otherwise-identical quotes distinct.
/// - parties, mints, amounts, expiry, mode — the trade itself.
pub fn compute_terms_hash(input: &TermsInput) -> [u8; 32] {
    let bond_amount = input.bond_amount.to_le_bytes();
    let cash_amount = input.cash_amount.to_le_bytes();
    let expiry = input.expiry.to_le_bytes();
    let mode = [input.settlement_mode as u8];

    hashv(&[
        TERMS_DOMAIN,
        input.program_id.as_ref(),
        input.cluster_domain,
        input.quote_id,
        input.seller.as_ref(),
        input.buyer.as_ref(),
        input.bond_mint.as_ref(),
        input.cash_mint.as_ref(),
        &bond_amount,
        &cash_amount,
        input.cash_commitment,
        &expiry,
        &mode,
    ])
    .to_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An owned copy of every term.
    ///
    /// `TermsInput` borrows, which makes it awkward to build in a test that
    /// wants to vary one field at a time. Keeping the values in one owned
    /// struct means a test reads as "clone the baseline, change one thing,
    /// assert the hash moved" — which is exactly what INV-03 claims.
    #[derive(Clone)]
    struct Fixture {
        program_id: Pubkey,
        cluster_domain: [u8; 32],
        quote_id: [u8; 32],
        seller: Pubkey,
        buyer: Pubkey,
        bond_mint: Pubkey,
        cash_mint: Pubkey,
        cash_commitment: [u8; 64],
        bond_amount: u64,
        cash_amount: u64,
        expiry: i64,
        settlement_mode: SettlementMode,
    }

    impl Fixture {
        /// The demo trade: 100 mock bonds against 95,000 mock dollars.
        fn new() -> Self {
            Self {
                program_id: Pubkey::new_unique(),
                cluster_domain: [7u8; 32],
                quote_id: [1u8; 32],
                seller: Pubkey::new_unique(),
                buyer: Pubkey::new_unique(),
                bond_mint: Pubkey::new_unique(),
                cash_mint: Pubkey::new_unique(),
                cash_commitment: [0u8; 64],
                bond_amount: 100,
                cash_amount: 95_000_000_000,
                expiry: 1_800_000_000,
                settlement_mode: SettlementMode::Public,
            }
        }

        fn terms(&self) -> TermsInput<'_> {
            TermsInput {
                program_id: &self.program_id,
                cluster_domain: &self.cluster_domain,
                quote_id: &self.quote_id,
                seller: &self.seller,
                buyer: &self.buyer,
                bond_mint: &self.bond_mint,
                cash_mint: &self.cash_mint,
                bond_amount: self.bond_amount,
                cash_amount: self.cash_amount,
                cash_commitment: &self.cash_commitment,
                expiry: self.expiry,
                settlement_mode: self.settlement_mode,
            }
        }

        fn hash(&self) -> [u8; 32] {
            compute_terms_hash(&self.terms())
        }
    }

    /// INV-03: changing any single bound field must change the hash.
    ///
    /// This is the test that makes "a quote cannot be altered after acceptance"
    /// meaningful. Every case below is a real attack: substitute the buyer,
    /// swap in a worthless mint, shave the bond amount, extend the expiry,
    /// replay onto another cluster.
    #[test]
    fn every_bound_field_changes_the_hash() {
        let baseline = Fixture::new();
        let reference = baseline.hash();

        /// Clone the baseline, mutate one field, assert the hash moved.
        macro_rules! assert_field_is_bound {
            ($label:literal, $mutate:expr) => {{
                let mut f = baseline.clone();
                #[allow(clippy::redundant_closure_call)]
                ($mutate)(&mut f);
                assert_ne!(
                    reference,
                    f.hash(),
                    concat!($label, " is not bound into terms_hash — INV-03 is broken")
                );
            }};
        }

        assert_field_is_bound!("program id", |f: &mut Fixture| f.program_id =
            Pubkey::new_unique());
        assert_field_is_bound!("cluster domain", |f: &mut Fixture| f.cluster_domain =
            [8u8; 32]);
        assert_field_is_bound!("nonce", |f: &mut Fixture| f.quote_id = [2u8; 32]);
        assert_field_is_bound!("seller", |f: &mut Fixture| f.seller = Pubkey::new_unique());
        assert_field_is_bound!("buyer", |f: &mut Fixture| f.buyer = Pubkey::new_unique());
        assert_field_is_bound!("bond mint", |f: &mut Fixture| f.bond_mint =
            Pubkey::new_unique());
        assert_field_is_bound!("cash mint", |f: &mut Fixture| f.cash_mint =
            Pubkey::new_unique());
        assert_field_is_bound!("bond amount", |f: &mut Fixture| f.bond_amount = 101);
        assert_field_is_bound!("cash amount", |f: &mut Fixture| f.cash_amount =
            95_000_000_001);
        assert_field_is_bound!("cash commitment", |f: &mut Fixture| f.cash_commitment =
            [9u8; 64]);
        assert_field_is_bound!("expiry", |f: &mut Fixture| f.expiry = 1_800_000_001);
        assert_field_is_bound!("settlement mode", |f: &mut Fixture| f.settlement_mode =
            SettlementMode::ConfidentialCash);
    }

    /// The hash must be a pure function of its inputs.
    #[test]
    fn hash_is_deterministic() {
        let f = Fixture::new();
        assert_eq!(f.hash(), f.hash());
        assert_eq!(f.hash(), f.clone().hash());
    }

    /// Swapping two same-width fields must not be a no-op — this is the
    /// property that fixed-width concatenation is supposed to give us. If
    /// seller and buyer could be transposed without changing the hash, an
    /// attacker could settle a quote in the wrong direction.
    #[test]
    fn swapping_parties_changes_the_hash() {
        let forward = Fixture::new();

        let mut reversed = forward.clone();
        std::mem::swap(&mut reversed.seller, &mut reversed.buyer);

        assert_ne!(forward.hash(), reversed.hash());
    }

    /// The same reasoning for the two mints: a quote to sell bonds for cash
    /// must not hash identically to a quote to sell cash for bonds.
    #[test]
    fn swapping_mints_changes_the_hash() {
        let forward = Fixture::new();

        let mut reversed = forward.clone();
        std::mem::swap(&mut reversed.bond_mint, &mut reversed.cash_mint);

        assert_ne!(forward.hash(), reversed.hash());
    }

    #[test]
    fn terminal_states_are_terminal() {
        assert!(QuoteStatus::Settled.is_terminal());
        assert!(QuoteStatus::Cancelled.is_terminal());
        assert!(QuoteStatus::Expired.is_terminal());
        assert!(!QuoteStatus::Created.is_terminal());
        assert!(!QuoteStatus::Accepted.is_terminal());
    }
}
