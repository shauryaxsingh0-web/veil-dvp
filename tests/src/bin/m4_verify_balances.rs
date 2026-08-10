//! Independently decrypt and assert the confidential balances of an M4 run.
//!
//! Uses **only the official crates** — `solana-zk-sdk` for key derivation and
//! decryption, `spl-token-2022-interface` for account parsing. No custom
//! cryptography, and no re-implementation of the derivation the SPL CLI uses.
//!
//! Derivation is the documented one: the token account's public key bytes are
//! the public seed, and `AeKey::new_from_signer` / `ElGamalKeypair::new_from_signer`
//! turn the owner's signature over that seed into the account's keys.
//!
//! **No key material is ever printed, returned or written.** The only outputs
//! are decrypted plaintext amounts and pass/fail lines.
//!
//! Account bytes are read from files rather than fetched over RPC, so this
//! binary needs no HTTP client and can be run against a captured snapshot.
//!
//! Usage:
//!   m4_verify_balances <sender.json> <sender_ata> <sender.bin> <expect_sender>
//!                      <recipient.json> <recipient_ata> <recipient.bin> <expect_recipient>

use std::process::exit;

use solana_keypair::Keypair;
use solana_zk_sdk::encryption::{
    auth_encryption::{AeCiphertext, AeKey},
    elgamal::ElGamalKeypair,
    pod::auth_encryption::PodAeCiphertext,
};
use spl_token_2022_interface::{
    extension::{
        confidential_transfer::ConfidentialTransferAccount, BaseStateWithExtensions,
        StateWithExtensions,
    },
    state::Account as TokenAccountState,
};

/// Read a Solana CLI keypair file (a JSON array of 64 bytes).
///
/// Parsed by hand to avoid a serde dependency. The bytes never leave this
/// function except as a `Keypair`, and are never formatted or logged.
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

fn fatal(msg: &str) -> ! {
    eprintln!("FATAL: {msg}");
    exit(2)
}

fn pubkey_from_str(s: &str) -> solana_pubkey::Pubkey {
    s.parse()
        .unwrap_or_else(|_| fatal(&format!("bad pubkey {s}")))
}

struct Checked {
    available: u64,
    pending_lo_zero: bool,
    pending_hi_zero: bool,
    counters_match: bool,
    elgamal_matches: bool,
}

/// Decrypt one account's confidential available balance and check its invariants.
fn check(owner_path: &str, ata: &str, data_path: &str) -> Checked {
    let owner = load_keypair(owner_path);
    let ata_key = pubkey_from_str(ata);
    let data =
        std::fs::read(data_path).unwrap_or_else(|e| fatal(&format!("read {data_path}: {e}")));

    let state = StateWithExtensions::<TokenAccountState>::unpack(&data)
        .unwrap_or_else(|e| fatal(&format!("unpack token account: {e}")));
    let ext = state
        .get_extension::<ConfidentialTransferAccount>()
        .unwrap_or_else(|e| fatal(&format!("no ConfidentialTransferAccount extension: {e}")));

    // Determine the public seed empirically rather than assuming it.
    //
    // The SPL client derives per-account keys from the owner's signature over a
    // "public seed". Which bytes constitute that seed is a convention, not
    // something the account data records, so the only sound way to establish it
    // is to try each candidate and see which one actually decrypts. The winner
    // is asserted against the on-chain `elgamal_pubkey` so this cannot silently
    // pick a seed that merely happens to produce a plausible number.
    let pod_probe: PodAeCiphertext = ext.decryptable_available_balance;
    let ct_probe: AeCiphertext = pod_probe
        .try_into()
        .unwrap_or_else(|_| fatal("decryptable_available_balance is not a valid AeCiphertext"));

    let mint_key = state.base.mint;
    let owner_key = state.base.owner;
    let candidates: [(&str, Vec<u8>); 4] = [
        ("token_account", ata_key.as_ref().to_vec()),
        ("empty", Vec::new()),
        ("mint", mint_key.as_ref().to_vec()),
        ("owner", owner_key.as_ref().to_vec()),
    ];

    let mut chosen: Option<(&str, AeKey, ElGamalKeypair)> = None;
    for (label, seed) in &candidates {
        let Ok(k) = AeKey::new_from_signer(&owner, seed) else {
            continue;
        };
        if k.decrypt(&ct_probe).is_some() {
            let Ok(eg) = ElGamalKeypair::new_from_signer(&owner, seed) else {
                continue;
            };
            chosen = Some((label, k, eg));
            break;
        }
    }
    let (seed_label, ae_key, elgamal) =
        chosen.unwrap_or_else(|| fatal("no candidate public seed produced a decryptable balance"));
    println!("           derivation_seed={seed_label}");

    // The derived ElGamal public key must equal the one the chain recorded.
    // This is the on-chain linkage proving these derived keys really belong to
    // this account, not merely that some key decrypts some ciphertext.
    let stored_elgamal: solana_zk_sdk::encryption::pod::elgamal::PodElGamalPubkey =
        ext.elgamal_pubkey;
    let derived_pod: solana_zk_sdk::encryption::pod::elgamal::PodElGamalPubkey =
        (*elgamal.pubkey()).into();
    let elgamal_matches = stored_elgamal == derived_pod;

    let pod_ct: PodAeCiphertext = ext.decryptable_available_balance;
    let ct: AeCiphertext = pod_ct
        .try_into()
        .unwrap_or_else(|_| fatal("decryptable_available_balance is not a valid AeCiphertext"));
    let available = ae_key
        .decrypt(&ct)
        .unwrap_or_else(|| fatal("AES decryption of available balance failed"));

    let zero_lo = ext.pending_balance_lo == Default::default();
    let zero_hi = ext.pending_balance_hi == Default::default();
    let expected: u64 = ext.expected_pending_balance_credit_counter.into();
    let actual: u64 = ext.actual_pending_balance_credit_counter.into();

    Checked {
        available,
        pending_lo_zero: zero_lo,
        pending_hi_zero: zero_hi,
        counters_match: expected == actual,
        elgamal_matches,
    }
}

/// Negative control: the same account, decrypted with a key derived from the
/// *wrong* seed, must not yield the true balance.
fn wrong_seed_rejected(owner_path: &str, data_path: &str, truth: u64) -> bool {
    let owner = load_keypair(owner_path);
    let bogus = solana_pubkey::Pubkey::new_unique();
    let Ok(k) = AeKey::new_from_signer(&owner, bogus.as_ref()) else {
        return true;
    };
    let Ok(data) = std::fs::read(data_path) else {
        return true;
    };
    let Ok(state) = StateWithExtensions::<TokenAccountState>::unpack(&data) else {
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

/// Negative control: a different owner must not decrypt this account.
fn wrong_signer_rejected(ata: &str, data_path: &str, truth: u64) -> bool {
    let stranger = Keypair::new();
    let ata_key = pubkey_from_str(ata);
    let Ok(k) = AeKey::new_from_signer(&stranger, ata_key.as_ref()) else {
        return true;
    };
    let Ok(data) = std::fs::read(data_path) else {
        return true;
    };
    let Ok(state) = StateWithExtensions::<TokenAccountState>::unpack(&data) else {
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
            "usage: m4_verify_balances <sender.json> <sender_ata> <sender.bin> <expect_sender> \
             <recipient.json> <recipient_ata> <recipient.bin> <expect_recipient>"
        );
        exit(2);
    }
    let (sk, sata, sbin, sexp) = (&a[1], &a[2], &a[3], a[4].parse::<u64>().unwrap());
    let (rk, rata, rbin, rexp) = (&a[5], &a[6], &a[7], a[8].parse::<u64>().unwrap());

    let mut failures = 0usize;
    let mut check_one = |label: &str, kp: &str, ata: &str, bin: &str, expect: u64| {
        let c = check(kp, ata, bin);
        let ok = c.available == expect;
        println!(
            "{:<10} available={:>12} expected={:>12} {}",
            label,
            c.available,
            expect,
            if ok { "PASS" } else { "FAIL" }
        );
        println!(
            "           elgamal_pubkey_matches={} pending_lo_zero={} pending_hi_zero={} counters_match={}",
            c.elgamal_matches, c.pending_lo_zero, c.pending_hi_zero, c.counters_match
        );
        if !ok
            || !c.elgamal_matches
            || !c.pending_lo_zero
            || !c.pending_hi_zero
            || !c.counters_match
        {
            failures += 1;
        }
        c.available
    };

    let s_actual = check_one("sender", sk, sata, sbin, sexp);
    let r_actual = check_one("recipient", rk, rata, rbin, rexp);

    // Negative controls — these must all reject.
    let neg = [
        (
            "wrong_seed(sender)",
            wrong_seed_rejected(sk, sbin, s_actual),
        ),
        (
            "wrong_signer(sender)",
            wrong_signer_rejected(sata, sbin, s_actual),
        ),
        (
            "wrong_seed(recipient)",
            wrong_seed_rejected(rk, rbin, r_actual),
        ),
        (
            "wrong_signer(recipient)",
            wrong_signer_rejected(rata, rbin, r_actual),
        ),
    ];
    for (label, rejected) in neg {
        println!(
            "{:<26} rejected={} {}",
            label,
            rejected,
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
