//! Independent decryption and assertion of M4 confidential balances.
//!
//! ## Why this crate exists outside the workspace
//!
//! It pins the exact dependency family `spl-token-cli 5.6.1` uses — the CLI that
//! *wrote* the ciphertexts this crate reads. Byte-compatibility with the writer
//! is the whole point, so the versions are `=`-pinned and the crate is excluded
//! from the workspace to keep the on-chain programs on the Anchor 1.1.2 family.
//!
//! ## The derivation, established from the CLI's own source
//!
//! `spl-token-cli 5.6.1` derives both confidential keys from the **`--owner`
//! signer** and a **hardcoded EMPTY public seed**:
//!
//! ```ignore
//! // src/command.rs:4193  Transfer --confidential
//! // src/command.rs:4866  ConfigureConfidentialTransferAccount
//! // src/command.rs:4952  WithdrawConfidentialTokens
//! // src/command.rs:4994  ApplyPendingBalance / DepositConfidentialTokens
//! let (elgamal_keypair, aes_key) = derive_confidential_keys(&*owner_signer, b"").unwrap();
//! ```
//!
//! Every one of those sites carries the CLI's own comment: *"Seed bytes are
//! hardcoded to be empty bytes for now."* The seed is therefore **not** the
//! token-account address — an earlier revision of this crate asserted that it
//! was, and that assertion was wrong.
//! `solana_zk_sdk::encryption::derivation` documents the seed as
//! caller-controlled and granularity-agnostic and enforces no convention, so the
//! convention has to be read off the writing client, which is what the citations
//! above do.
//!
//! Two things differed from the failed attempts, and both had to be right:
//!
//! * **KDF.** `solana-zk-sdk` 4.0.0 derived via a non-standard
//!   `Truncate-128(SHA3-512(..))`. In 7.0.1 those constructors are renamed
//!   `*_new_from_signer_legacy` and deprecated; the current derivation is
//!   HKDF-SHA512 (`encryption::derivation::derive_confidential_keys`).
//! * **Public seed.** Empty, not the token-account address.
//!
//! Measured: HKDF + empty seed reproduces the on-chain `elgamal_pubkey` and
//! decrypts. HKDF + token-account, HKDF + owner, legacy + empty and legacy +
//! token-account all fail to reproduce it.
//!
//! ## What is asserted
//!
//! Per account: the derived ElGamal public key equals the one the account
//! records (checked **before** any decryption — a plaintext that happened to
//! look plausible would otherwise prove nothing about *whose* account it is);
//! the AES `decryptable_available_balance` decrypts to the expected amount; the
//! **ElGamal `available_balance` ciphertext independently decrypts to the same
//! amount** (the AES field is a client-written convenience cache, the ElGamal
//! ciphertext is what the program actually operates on); the public SPL balance
//! is exact; both pending halves are zero; and the pending credit counters agree.
//!
//! ## Secrets
//!
//! No AES key, ElGamal secret, keypair byte, signature or seed is ever printed,
//! returned or serialised. Output is public addresses, plaintext amounts and
//! pass/fail booleans.

use solana_keypair::Keypair;
use solana_signer::Signer;
use solana_zk_sdk::encryption::{
    auth_encryption::AeCiphertext, derivation::derive_confidential_keys, elgamal::ElGamalCiphertext,
};
use solana_zk_sdk_pod::encryption::elgamal::PodElGamalPubkey;
use spl_token_2022_interface::{
    extension::{
        confidential_transfer::ConfidentialTransferAccount, BaseStateWithExtensions,
        StateWithExtensions,
    },
    state::{Account as TokenAccountState, Mint as MintState},
};

/// The public seed `spl-token-cli 5.6.1` hardcodes. A constant, not a candidate:
/// nothing in this crate probes for seeds.
pub const CLI_PUBLIC_SEED: &[u8] = b"";

/// Outcome of verifying one confidential token account.
#[derive(Debug)]
pub struct Verdict {
    /// AES-decrypted `decryptable_available_balance`.
    pub aes_available: u64,
    /// ElGamal-decrypted `available_balance` — the authoritative ciphertext.
    pub elgamal_available: Option<u64>,
    pub public_balance: u64,
    pub elgamal_pubkey_matches: bool,
    /// Compatibility diagnostic only. Never a route to acceptance.
    pub legacy_would_match: bool,
    pub pending_lo_zero: bool,
    pub pending_hi_zero: bool,
    pub counters_match: bool,
    pub approved: bool,
}

/// Why a verification attempt could not produce a `Verdict`.
#[derive(Debug, PartialEq, Eq)]
pub enum VerifyError {
    Unpack,
    NoExtension,
    /// The supplied keypair does not own the account.
    NotOwner,
    Derivation,
    /// The derived ElGamal public key does not equal the stored one. Carries the
    /// legacy-KDF compatibility diagnostic so the caller can report *why*
    /// without ever falling back to it.
    ElGamalPubkeyMismatch {
        legacy_would_match: bool,
    },
    AesDecryptFailed,
}

/// Read a Solana CLI keypair file (JSON array of 64 bytes).
///
/// Hand-parsed to avoid a serde dependency. The bytes never leave this function
/// except as a `Keypair`, and are never formatted or logged.
pub fn load_keypair(path: &str) -> Result<Keypair, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let mut bytes: Vec<u8> = Vec::with_capacity(64);
    for s in raw
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .filter(|s| !s.trim().is_empty())
    {
        bytes.push(
            s.trim()
                .parse::<u8>()
                .map_err(|_| "bad keypair byte".to_string())?,
        );
    }
    if bytes.len() != 64 {
        return Err("keypair file is not 64 bytes".into());
    }
    Keypair::try_from(&bytes[..]).map_err(|_| "invalid keypair".into())
}

/// Total supply from a raw Token-2022 mint account snapshot.
pub fn mint_supply(data: &[u8]) -> Result<u64, VerifyError> {
    StateWithExtensions::<MintState>::unpack(data)
        .map(|s| s.base.supply)
        .map_err(|_| VerifyError::Unpack)
}

/// Verify one confidential token account against the owner's keypair.
///
/// The ElGamal public-key linkage is checked **before** any decryption is
/// attempted, so a mismatch is reported as a derivation failure rather than
/// silently producing a wrong plaintext.
pub fn verify_account(owner: &Keypair, data: &[u8]) -> Result<Verdict, VerifyError> {
    let state =
        StateWithExtensions::<TokenAccountState>::unpack(data).map_err(|_| VerifyError::Unpack)?;
    let ext = state
        .get_extension::<ConfidentialTransferAccount>()
        .map_err(|_| VerifyError::NoExtension)?;

    // The keypair must actually own this account, or the rest is meaningless.
    if state.base.owner != owner.pubkey() {
        return Err(VerifyError::NotOwner);
    }

    // The CLI's derivation: HKDF-SHA512 over a signature by the --owner signer
    // of `HKDF_SALT || ""`. A single call, no candidates.
    let (elgamal, ae_key) =
        derive_confidential_keys(owner, CLI_PUBLIC_SEED).map_err(|_| VerifyError::Derivation)?;

    // On-chain linkage, checked BEFORE any decryption.
    let derived: PodElGamalPubkey = (*elgamal.pubkey()).into();
    let elgamal_pubkey_matches = derived == ext.elgamal_pubkey;

    // Compatibility diagnostic ONLY. An account provisioned by an older client
    // would match here. That is reported, never accepted: an account created by
    // CLI 5.6.1 must match the current KDF, and falling back would hide a real
    // divergence behind a passing check.
    let legacy_would_match = legacy_pubkey_matches(owner, CLI_PUBLIC_SEED, &ext.elgamal_pubkey);

    if !elgamal_pubkey_matches {
        return Err(VerifyError::ElGamalPubkeyMismatch { legacy_would_match });
    }

    let ct: AeCiphertext = ext
        .decryptable_available_balance
        .try_into()
        .map_err(|_| VerifyError::AesDecryptFailed)?;
    let aes_available = ae_key.decrypt(&ct).ok_or(VerifyError::AesDecryptFailed)?;

    // Independent cross-check against the ciphertext the PROGRAM operates on.
    // `decryptable_available_balance` is a client-written cache; if only that
    // decrypted, a malicious or buggy client could have written anything there.
    let elgamal_available = TryInto::<ElGamalCiphertext>::try_into(ext.available_balance)
        .ok()
        .and_then(|c| elgamal.secret().decrypt_u32(&c));

    let expected: u64 = ext.expected_pending_balance_credit_counter.into();
    let actual: u64 = ext.actual_pending_balance_credit_counter.into();

    Ok(Verdict {
        aes_available,
        elgamal_available,
        public_balance: state.base.amount,
        elgamal_pubkey_matches,
        legacy_would_match,
        pending_lo_zero: ext.pending_balance_lo == Default::default(),
        pending_hi_zero: ext.pending_balance_hi == Default::default(),
        counters_match: expected == actual,
        approved: bool::from(ext.approved),
    })
}

/// Deprecated pre-migration KDF, retained solely so a mismatch can be explained.
/// Never used to accept a balance.
pub fn legacy_pubkey_matches(owner: &Keypair, seed: &[u8], stored: &PodElGamalPubkey) -> bool {
    #[allow(deprecated)]
    solana_zk_sdk::encryption::elgamal::ElGamalKeypair::new_from_signer_legacy(owner, seed)
        .map(|eg| {
            let p: PodElGamalPubkey = (*eg.pubkey()).into();
            &p == stored
        })
        .unwrap_or(false)
}

/// Which confidential ciphertext a negative control should corrupt.
#[derive(Clone, Copy, Debug)]
pub enum Ciphertext {
    /// The AES `decryptable_available_balance` — the client-written cache.
    Aes,
    /// The ElGamal `available_balance` — what the program operates on.
    ElGamal,
}

/// Return a copy of `data` with one byte of the named ciphertext flipped.
///
/// Targeting the field explicitly matters. Flipping the *last* byte of a
/// Token-2022 account snapshot corrupts
/// `actual_pending_balance_credit_counter`, not any ciphertext, so a control
/// built that way silently tests nothing — the balance still decrypts. This
/// crate's first draft had exactly that bug and its own test caught it.
pub fn corrupt_ciphertext(data: &[u8], which: Ciphertext) -> Option<Vec<u8>> {
    use spl_token_2022_interface::extension::{BaseStateWithExtensionsMut, StateWithExtensionsMut};
    let mut buf = data.to_vec();
    {
        let mut state = StateWithExtensionsMut::<TokenAccountState>::unpack(&mut buf).ok()?;
        let ext = state
            .get_extension_mut::<ConfidentialTransferAccount>()
            .ok()?;
        match which {
            Ciphertext::Aes => ext.decryptable_available_balance.0[0] ^= 0xFF,
            Ciphertext::ElGamal => ext.available_balance.0[0] ^= 0xFF,
        }
    }
    Some(buf)
}

/// Negative-control helper. Returns true when the attempt correctly **fails** to
/// recover `truth` — because derivation errors, the account will not unpack, or
/// the decrypted value differs.
pub fn rejects(owner: &Keypair, seed: &[u8], data: &[u8], truth: u64) -> bool {
    let Ok((_, k)) = derive_confidential_keys(owner, seed) else {
        return true;
    };
    let Ok(state) = StateWithExtensions::<TokenAccountState>::unpack(data) else {
        return true;
    };
    let Ok(ext) = state.get_extension::<ConfidentialTransferAccount>() else {
        return true;
    };
    let Ok(ct) = TryInto::<AeCiphertext>::try_into(ext.decryptable_available_balance) else {
        return true;
    };
    !matches!(k.decrypt(&ct), Some(v) if v == truth)
}

/// As [`rejects`], but against the ElGamal `available_balance` ciphertext.
pub fn rejects_elgamal(owner: &Keypair, seed: &[u8], data: &[u8], truth: u64) -> bool {
    let Ok((eg, _)) = derive_confidential_keys(owner, seed) else {
        return true;
    };
    let Ok(state) = StateWithExtensions::<TokenAccountState>::unpack(data) else {
        return true;
    };
    let Ok(ext) = state.get_extension::<ConfidentialTransferAccount>() else {
        return true;
    };
    let Ok(ct) = TryInto::<ElGamalCiphertext>::try_into(ext.available_balance) else {
        return true;
    };
    !matches!(eg.secret().decrypt_u32(&ct), Some(v) if v == truth)
}

// ---------------------------------------------------------------- manifest --

pub struct AccountSpec {
    pub label: String,
    pub keypair: String,
    pub ata: String,
    pub snapshot: String,
    pub expect_confidential: u64,
    pub expect_public: u64,
}

pub struct Manifest {
    pub mint_snapshot: String,
    pub expect_supply: u64,
    pub accounts: Vec<AccountSpec>,
}

/// Tab-separated, comment-tolerant. Deliberately not JSON: no serde dependency,
/// and every field is read explicitly rather than by derive.
///
/// ```text
/// MINT    <snapshot>  <expect_supply>
/// ACCOUNT <label> <keypair> <ata> <snapshot> <expect_confidential> <expect_public>
/// ```
pub fn parse_manifest(raw: &str) -> Result<Manifest, String> {
    let mut mint_snapshot = None;
    let mut expect_supply = 0u64;
    let mut accounts = Vec::new();

    for (n, line) in raw.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').map(str::trim).collect();
        let num = |s: &str| -> Result<u64, String> {
            s.parse()
                .map_err(|_| format!("manifest line {}: bad number {s}", n + 1))
        };
        match f[0] {
            "MINT" if f.len() == 3 => {
                mint_snapshot = Some(f[1].to_string());
                expect_supply = num(f[2])?;
            }
            "ACCOUNT" if f.len() == 7 => accounts.push(AccountSpec {
                label: f[1].to_string(),
                keypair: f[2].to_string(),
                ata: f[3].to_string(),
                snapshot: f[4].to_string(),
                expect_confidential: num(f[5])?,
                expect_public: num(f[6])?,
            }),
            _ => return Err(format!("manifest line {}: unrecognised record", n + 1)),
        }
    }

    Ok(Manifest {
        mint_snapshot: mint_snapshot.ok_or("manifest has no MINT record")?,
        expect_supply,
        accounts,
    })
}
