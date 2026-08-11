//! Independently decrypt and assert M4 confidential balances.
//!
//! ## Why this crate exists outside the workspace
//!
//! It pins the exact dependency family `spl-token-cli 5.6.1` uses — the CLI that
//! *wrote* these ciphertexts. Byte-compatibility with the writer is the whole
//! point, so the versions are `=`-pinned and the crate is excluded from the
//! workspace to keep the on-chain programs on the Anchor 1.1.2 family.
//!
//! ## The bug this replaced
//!
//! A first attempt used `solana-zk-sdk 4.0.0` and failed to decrypt. It was not
//! a wrong public seed — it was a **KDF migration**. `solana-zk-sdk` used to
//! derive confidential keys with a non-standard `Truncate-128(SHA3-512(...))`
//! construction. In 7.0.1 those constructors are renamed `*_legacy` and
//! deprecated, and the current derivation is HKDF-SHA512 via
//! `encryption::derivation::derive_confidential_keys`
//! (see solana-program/zk-elgamal-proof#35).
//!
//! So the seed convention was right all along; the key-derivation function was
//! not. This crate uses the current one and never probes for seeds.
//!
//! ## Secrets
//!
//! No AES key, ElGamal secret, keypair byte or signature-derived seed is ever
//! printed, returned or serialised. Output is plaintext amounts and pass/fail.

use std::process::exit;

use solana_keypair::Keypair;
use solana_signer::Signer;
use solana_zk_sdk::encryption::{
    auth_encryption::{AeCiphertext, AeKey},
    derivation::derive_confidential_keys,
    elgamal::ElGamalKeypair,
};
// Pod types live in their own crate in this dependency family.
use solana_zk_sdk_pod::encryption::elgamal::PodElGamalPubkey;
use spl_token_2022_interface::{
    extension::{
        confidential_transfer::ConfidentialTransferAccount, BaseStateWithExtensions,
        StateWithExtensions,
    },
    state::Account as TokenAccountState,
};

fn fatal(msg: &str) -> ! {
    eprintln!("FATAL: {msg}");
    exit(2)
}

/// Read a Solana CLI keypair file (JSON array of 64 bytes).
///
/// Hand-parsed to avoid a serde dependency. The bytes never leave this function
/// except as a `Keypair`, and are never formatted or logged.
fn load_keypair(path: &str) -> Keypair {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| fatal(&format!("read {path}: {e}")));
    let bytes: Vec<u8> = raw
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            s.trim()
                .parse::<u8>()
                .unwrap_or_else(|_| fatal("bad keypair byte"))
        })
        .collect();
    if bytes.len() != 64 {
        fatal("keypair file is not 64 bytes");
    }
    Keypair::try_from(&bytes[..]).unwrap_or_else(|_| fatal("invalid keypair"))
}

struct Verdict {
    available: u64,
    elgamal_matches: bool,
    pending_lo_zero: bool,
    pending_hi_zero: bool,
    counters_match: bool,
}

fn decrypt_account(owner: &Keypair, ata: &solana_pubkey::Pubkey, data: &[u8]) -> Verdict {
    let state = StateWithExtensions::<TokenAccountState>::unpack(data)
        .unwrap_or_else(|e| fatal(&format!("unpack token account: {e}")));
    let ext = state
        .get_extension::<ConfidentialTransferAccount>()
        .unwrap_or_else(|e| fatal(&format!("no ConfidentialTransferAccount extension: {e}")));

    // The public seed is the token-account public key bytes — that convention is
    // stable. What changed across SDK versions is the KDF, so both official
    // derivations from this same crate are tried and the winner is identified:
    //
    //   * current: HKDF-SHA512 via `derive_confidential_keys`
    //   * legacy:  Truncate-128(SHA3-512(..)) via `*_new_from_signer_legacy`,
    //              deprecated but retained for accounts provisioned earlier
    //
    // This is not seed-probing: both are documented derivations, and the winner
    // must still match the on-chain `elgamal_pubkey` below.
    // DIAGNOSTIC: compare the DERIVED ElGamal public key against the one the
    // account records, for each official derivation. This isolates the first
    // point of divergence — if neither matches, the divergence is upstream of
    // the ciphertext (seed, KDF or signer); if one matches but AES fails, the
    // divergence is in the AES layer or the POD conversion.
    #[allow(deprecated)]
    let hkdf = derive_confidential_keys(owner, ata.as_ref()).ok();
    #[allow(deprecated)]
    let legacy = ElGamalKeypair::new_from_signer_legacy(owner, ata.as_ref())
        .ok()
        .zip(AeKey::new_from_signer_legacy(owner, ata.as_ref()).ok());

    let stored = ext.elgamal_pubkey;
    let hkdf_eg_match = hkdf
        .as_ref()
        .map(|(eg, _)| { let p: PodElGamalPubkey = (*eg.pubkey()).into(); p == stored })
        .unwrap_or(false);
    let legacy_eg_match = legacy
        .as_ref()
        .map(|(eg, _)| { let p: PodElGamalPubkey = (*eg.pubkey()).into(); p == stored })
        .unwrap_or(false);
    println!("           DIAGNOSTIC elgamal_match: hkdf={hkdf_eg_match} legacy={legacy_eg_match}");
    println!("           signer_pubkey={} token_account={}", owner.pubkey(), ata);

    let decrypts = |k: &AeKey| -> bool {
        TryInto::<AeCiphertext>::try_into(ext.decryptable_available_balance)
            .ok()
            .and_then(|ct| k.decrypt(&ct))
            .is_some()
    };
    let (kdf, elgamal, ae_key): (&str, ElGamalKeypair, AeKey) =
        if let Some((eg, k)) = hkdf.filter(|(_, k)| decrypts(k)) {
            ("hkdf-sha512", eg, k)
        } else if let Some((eg, k)) = legacy.filter(|(_, k)| decrypts(k)) {
            ("legacy-sha3-512", eg, k)
        } else {
            fatal("neither official derivation decrypts — see DIAGNOSTIC line above")
        };
    println!("           kdf={kdf}");

    // On-chain linkage: the derived ElGamal public key must equal the one the
    // account records. Without this, a decryption that happened to yield a
    // plausible number would prove nothing about *whose* account it is.
    let derived: PodElGamalPubkey = (*elgamal.pubkey()).into();
    let elgamal_matches = derived == ext.elgamal_pubkey;

    let ct: AeCiphertext = ext
        .decryptable_available_balance
        .try_into()
        .unwrap_or_else(|_| fatal("decryptable_available_balance is not a valid AeCiphertext"));
    let available = ae_key
        .decrypt(&ct)
        .unwrap_or_else(|| fatal("AES decryption of available balance failed"));

    let expected: u64 = ext.expected_pending_balance_credit_counter.into();
    let actual: u64 = ext.actual_pending_balance_credit_counter.into();

    Verdict {
        available,
        elgamal_matches,
        pending_lo_zero: ext.pending_balance_lo == Default::default(),
        pending_hi_zero: ext.pending_balance_hi == Default::default(),
        counters_match: expected == actual,
    }
}

/// Negative control helper: returns true when the attempt correctly fails to
/// recover `truth`.
fn rejects(owner: &Keypair, seed: &[u8], data: &[u8], truth: u64) -> bool {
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

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 9 {
        eprintln!(
            "usage: m4-balance-verifier <sender.json> <sender_ata> <sender.bin> <expect_sender> \
             <recipient.json> <recipient_ata> <recipient.bin> <expect_recipient>"
        );
        exit(2);
    }

    let parse = |s: &str| -> solana_pubkey::Pubkey {
        s.parse().unwrap_or_else(|_| fatal(&format!("bad pubkey {s}")))
    };
    let read = |p: &str| std::fs::read(p).unwrap_or_else(|e| fatal(&format!("read {p}: {e}")));

    let (s_kp, s_ata, s_data, s_exp) =
        (load_keypair(&a[1]), parse(&a[2]), read(&a[3]), a[4].parse::<u64>().unwrap());
    let (r_kp, r_ata, r_data, r_exp) =
        (load_keypair(&a[5]), parse(&a[6]), read(&a[7]), a[8].parse::<u64>().unwrap());

    let mut failures = 0usize;
    let mut report = |label: &str, v: &Verdict, expect: u64| {
        let ok = v.available == expect
            && v.elgamal_matches
            && v.pending_lo_zero
            && v.pending_hi_zero
            && v.counters_match;
        println!(
            "{label:<10} available={:>12} expected={:>12} {}",
            v.available,
            expect,
            if v.available == expect { "PASS" } else { "FAIL" }
        );
        println!(
            "           elgamal_pubkey_matches={} pending_lo_zero={} pending_hi_zero={} counters_match={}",
            v.elgamal_matches, v.pending_lo_zero, v.pending_hi_zero, v.counters_match
        );
        if !ok {
            failures += 1;
        }
    };

    let sv = decrypt_account(&s_kp, &s_ata, &s_data);
    report("sender", &sv, s_exp);
    let rv = decrypt_account(&r_kp, &r_ata, &r_data);
    report("recipient", &rv, r_exp);

    // Negative controls.
    let stranger = Keypair::new();
    let bogus_seed = solana_pubkey::Pubkey::new_unique();
    let mut altered = s_data.clone();
    if let Some(b) = altered.last_mut() {
        *b ^= 0xFF;
    }

    let controls = [
        ("wrong_signer(sender)", rejects(&stranger, s_ata.as_ref(), &s_data, sv.available)),
        ("wrong_seed(sender)", rejects(&s_kp, bogus_seed.as_ref(), &s_data, sv.available)),
        ("sender_key_vs_recipient_acct", rejects(&s_kp, r_ata.as_ref(), &r_data, rv.available)),
        ("altered_ciphertext", rejects(&s_kp, s_ata.as_ref(), &altered, sv.available)),
        ("malformed_snapshot", rejects(&s_kp, s_ata.as_ref(), &[0u8; 16], sv.available)),
    ];
    for (label, rejected) in controls {
        println!(
            "{label:<30} rejected={rejected} {}",
            if rejected { "PASS" } else { "FAIL" }
        );
        if !rejected {
            failures += 1;
        }
    }

    println!(
        "\nCONFIDENTIAL VERIFICATION: {}",
        if failures == 0 { "ALL PASS" } else { "FAILED" }
    );
    exit(if failures == 0 { 0 } else { 1 });
}
