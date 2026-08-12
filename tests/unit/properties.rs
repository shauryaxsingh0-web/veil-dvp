//! Property tests over the pure logic that everything else trusts.
//!
//! These are the functions with no accounts, no CPIs and no validator — which
//! makes them the only parts of the program where a *property* can be checked
//! over thousands of inputs rather than a handful of examples.
//!
//! ## Why there is no `proptest` dependency
//!
//! A deterministic generator written here is worth more than a crate for this
//! particular job: every failure is reproducible from the seed printed in the
//! assertion, the sample set is identical on every machine and in CI, and it
//! adds nothing to the dependency surface of a project whose whole pitch is
//! that its supply chain is small and pinned. The generator is a 64-bit LCG —
//! adequate for spreading inputs across a domain, and deliberately not used for
//! anything cryptographic.

use veil_settlement::{
    confidential_binding::{reconstruct_destination_ciphertext, VALIDITY_BODY_LEN},
    math,
    state::{compute_terms_hash, QuoteStatus, SettlementMode, TermsInput},
};

use anchor_lang::prelude::Pubkey;

/// A deterministic 64-bit linear congruential generator (Knuth's constants).
///
/// Not cryptographic and not used as such: its only job is to spread test
/// inputs across a domain in a way that is identical on every run.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }
    fn next_bytes<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0u8; N];
        for chunk in out.chunks_mut(8) {
            let v = self.next_u64().to_le_bytes();
            let n = chunk.len();
            chunk.copy_from_slice(&v[..n]);
        }
        out
    }
    fn next_pubkey(&mut self) -> Pubkey {
        Pubkey::new_from_array(self.next_bytes::<32>())
    }
}

// ------------------------------------------------------ checked arithmetic --

/// INV-10: `add` agrees with `u64::checked_add` on every input, including the
/// boundary. A wrapping add here would be a silent balance corruption.
#[test]
fn checked_add_never_wraps() {
    let mut rng = Rng::new(0x5EED_0001);
    for i in 0..20_000u32 {
        let (a, b) = (rng.next_u64(), rng.next_u64());
        assert_eq!(
            math::add(a, b).ok(),
            a.checked_add(b),
            "add({a}, {b}) diverged from checked_add at iteration {i}"
        );
    }
    // The boundary itself, which a random sample would essentially never hit.
    assert_eq!(math::add(u64::MAX, 0).ok(), Some(u64::MAX));
    assert!(math::add(u64::MAX, 1).is_err());
    assert!(math::add(u64::MAX, u64::MAX).is_err());
}

#[test]
fn checked_sub_never_wraps() {
    let mut rng = Rng::new(0x5EED_0002);
    for i in 0..20_000u32 {
        let (a, b) = (rng.next_u64(), rng.next_u64());
        assert_eq!(
            math::sub(a, b).ok(),
            a.checked_sub(b),
            "sub({a}, {b}) diverged at iteration {i}"
        );
    }
    assert_eq!(math::sub(0, 0).ok(), Some(0));
    assert!(math::sub(0, 1).is_err());
}

#[test]
fn checked_mul_never_wraps() {
    let mut rng = Rng::new(0x5EED_0003);
    for i in 0..20_000u32 {
        // Narrowed so a useful fraction of samples do *not* overflow; with full
        // 64-bit inputs almost every product would, and the test would only be
        // checking that errors are returned.
        let a = rng.next_u64() >> 32;
        let b = rng.next_u64() >> 32;
        assert_eq!(
            math::mul(a, b).ok(),
            a.checked_mul(b),
            "mul({a}, {b}) diverged at iteration {i}"
        );
    }
    assert!(math::mul(u64::MAX, 2).is_err());
    assert_eq!(math::mul(u64::MAX, 0).ok(), Some(0));
}

#[test]
fn checked_i64_arithmetic_never_wraps() {
    let mut rng = Rng::new(0x5EED_0004);
    for _ in 0..20_000u32 {
        let a = rng.next_u64() as i64;
        let b = rng.next_u64() as i64;
        assert_eq!(math::add_i64(a, b).ok(), a.checked_add(b));
        assert_eq!(math::sub_i64(a, b).ok(), a.checked_sub(b));
    }
    assert!(math::add_i64(i64::MAX, 1).is_err());
    assert!(math::sub_i64(i64::MIN, 1).is_err());
}

// ---------------------------------------------------------- terms hashing --

/// Owned mirror of `TermsInput`, so a test can vary one field at a time.
#[derive(Clone, PartialEq, Eq)]
struct Terms {
    program_id: Pubkey,
    cluster_domain: [u8; 32],
    quote_id: [u8; 32],
    seller: Pubkey,
    buyer: Pubkey,
    bond_mint: Pubkey,
    cash_mint: Pubkey,
    bond_amount: u64,
    cash_amount: u64,
    cash_commitment: [u8; 64],
    expiry: i64,
    settlement_mode: SettlementMode,
}

impl Terms {
    fn random(rng: &mut Rng) -> Self {
        Self {
            program_id: rng.next_pubkey(),
            cluster_domain: rng.next_bytes::<32>(),
            quote_id: rng.next_bytes::<32>(),
            seller: rng.next_pubkey(),
            buyer: rng.next_pubkey(),
            bond_mint: rng.next_pubkey(),
            cash_mint: rng.next_pubkey(),
            bond_amount: rng.next_u64(),
            cash_amount: rng.next_u64(),
            cash_commitment: rng.next_bytes::<64>(),
            expiry: rng.next_u64() as i64,
            settlement_mode: if rng.next_u64() & 1 == 0 {
                SettlementMode::Public
            } else {
                SettlementMode::ConfidentialCash
            },
        }
    }

    fn hash(&self) -> [u8; 32] {
        compute_terms_hash(&TermsInput {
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
        })
    }
}

/// INV-03: distinct terms must produce distinct hashes.
///
/// The unit test in `state/quote.rs` proves each field is *bound* by varying it
/// once. This is the complementary property: across a large random sample, no
/// two different term sets ever collide, and identical ones always agree.
#[test]
fn distinct_terms_never_collide() {
    let mut rng = Rng::new(0x5EED_0010);
    let mut seen: std::collections::HashMap<[u8; 32], usize> = std::collections::HashMap::new();

    for i in 0..5_000usize {
        let t = Terms::random(&mut rng);
        let h = t.hash();
        assert_eq!(h, t.hash(), "hashing is not deterministic at sample {i}");
        if let Some(previous) = seen.insert(h, i) {
            panic!("terms hash collision between samples {previous} and {i} — INV-03 is broken");
        }
    }
}

/// A one-bit change anywhere in the preimage must change the hash. Checked on
/// the two fields most likely to be attacked: the amount and the commitment.
#[test]
fn a_single_bit_flip_changes_the_hash() {
    let mut rng = Rng::new(0x5EED_0011);
    for _ in 0..2_000usize {
        let base = Terms::random(&mut rng);
        let reference = base.hash();

        let mut bumped_amount = base.clone();
        bumped_amount.bond_amount = bumped_amount.bond_amount.wrapping_add(1);
        assert_ne!(reference, bumped_amount.hash(), "bond amount +1 collided");

        let mut flipped_commitment = base.clone();
        let bit = (rng.next_u64() % 512) as usize;
        flipped_commitment.cash_commitment[bit / 8] ^= 1 << (bit % 8);
        assert_ne!(
            reference,
            flipped_commitment.hash(),
            "a single commitment bit flip collided"
        );
    }
}

/// The fixed-width concatenation must not be re-partitionable: swapping two
/// same-width fields has to change the hash, or a quote could be settled in the
/// wrong direction.
#[test]
fn transposing_same_width_fields_changes_the_hash() {
    let mut rng = Rng::new(0x5EED_0012);
    for _ in 0..2_000usize {
        let forward = Terms::random(&mut rng);
        let reference = forward.hash();

        let mut parties = forward.clone();
        std::mem::swap(&mut parties.seller, &mut parties.buyer);
        if parties != forward {
            assert_ne!(reference, parties.hash(), "seller/buyer transpose collided");
        }

        let mut mints = forward.clone();
        std::mem::swap(&mut mints.bond_mint, &mut mints.cash_mint);
        if mints != forward {
            assert_ne!(reference, mints.hash(), "mint transpose collided");
        }

        let mut amounts = forward.clone();
        std::mem::swap(&mut amounts.bond_amount, &mut amounts.cash_amount);
        if amounts != forward {
            assert_ne!(reference, amounts.hash(), "amount transpose collided");
        }
    }
}

// -------------------------------------------- confidential reconstruction --

/// INV-22's on-chain reconstruction reads attacker-supplied account bytes. It
/// must never panic on any input — a panic in a Solana program is an abort, and
/// an abort on malformed input is a denial-of-service surface.
///
/// This is the fuzz-shaped test: thousands of random bodies of random lengths,
/// including every length near the boundary, asserting only that the function
/// *returns* rather than what it returns.
#[test]
fn reconstruction_never_panics_on_arbitrary_bytes() {
    let mut rng = Rng::new(0x5EED_0020);

    // Every length from empty to just past the real one, exhaustively.
    for len in 0..=(VALIDITY_BODY_LEN + 8) {
        let body: Vec<u8> = (0..len).map(|_| rng.next_u64() as u8).collect();
        let _ = reconstruct_destination_ciphertext(&body);
    }

    // Then a wide random sample at the correct length, which is where the curve
    // arithmetic actually runs and where an invalid compressed point must be
    // rejected rather than unwrapped.
    for _ in 0..2_000usize {
        let body: Vec<u8> = (0..VALIDITY_BODY_LEN)
            .map(|_| rng.next_u64() as u8)
            .collect();
        let _ = reconstruct_destination_ciphertext(&body);
    }
}

/// Random 32-byte strings are almost never valid compressed ristretto points,
/// so the overwhelming majority of these must be *rejected* — not silently
/// treated as the identity. If this ever started passing, the point validation
/// would have been lost.
#[test]
fn reconstruction_rejects_garbage_curve_points() {
    let mut rng = Rng::new(0x5EED_0021);
    let mut rejected = 0usize;
    const SAMPLES: usize = 500;

    for _ in 0..SAMPLES {
        let body: Vec<u8> = (0..VALIDITY_BODY_LEN)
            .map(|_| rng.next_u64() as u8)
            .collect();
        if reconstruct_destination_ciphertext(&body).is_err() {
            rejected += 1;
        }
    }
    assert!(
        rejected * 2 > SAMPLES,
        "only {rejected}/{SAMPLES} random bodies were rejected — curve validation looks weakened"
    );
}

// ------------------------------------------------------- the state machine --

/// Terminality is the structural half of INV-06, and it is a total function:
/// every variant is either terminal or not, and the set never changes.
#[test]
fn terminality_is_exactly_the_three_end_states() {
    let all = [
        (QuoteStatus::Created, false),
        (QuoteStatus::Accepted, false),
        (QuoteStatus::Settled, true),
        (QuoteStatus::Cancelled, true),
        (QuoteStatus::Expired, true),
    ];
    for (status, expected) in all {
        assert_eq!(
            status.is_terminal(),
            expected,
            "{status:?} terminality changed — every terminal route depends on this"
        );
    }
    assert_eq!(
        all.iter().filter(|(_, t)| *t).count(),
        3,
        "the number of terminal states changed"
    );
}
