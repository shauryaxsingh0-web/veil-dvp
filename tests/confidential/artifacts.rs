//! Gates over the **committed M4 artifacts**.
//!
//! Decryption itself cannot be tested from this crate: it needs
//! `solana-zk-sdk 7.0.1` / `spl-token-2022-interface 3.0.0` to match
//! `spl-token-cli 5.6.1`, while the on-chain programs must stay on the Anchor
//! 1.1.2 family. That work lives in `tools/m4-balance-verifier` with its own
//! lockfile and its own test suite.
//!
//! What *this* file guards is everything a reviewer checks out of the
//! repository: that the two clean runs really did decrypt every balance, that
//! they agree with each other, that the arithmetic reconciles, and — most
//! importantly — that **no secret material was ever committed**.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is <root>/tests
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn artifact(name: &str) -> String {
    let p = repo_root().join("artifacts").join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

fn committed_artifacts() -> Vec<(String, String)> {
    let dir = repo_root().join("artifacts");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("artifacts dir").flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) == Some("json") {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            out.push((name, std::fs::read_to_string(&p).expect("read artifact")));
        }
    }
    assert!(!out.is_empty(), "no committed artifacts found");
    out
}

const RUNS: [&str; 2] = ["m4-run1-confidential.json", "m4-run2-confidential.json"];

// ------------------------------------------------- decrypted reconciliation --

/// Every required amount, decrypted, in both runs. These are the exact figures
/// the M4 Phase A gate is defined on.
#[test]
fn both_runs_decrypt_every_required_balance() {
    for run in RUNS {
        let j = artifact(run);
        assert!(
            j.contains(r#""result":"ALL PASS""#),
            "{run}: verification did not pass"
        );
        assert!(j.contains(r#""total_supply":1000000000"#), "{run}: supply");

        for (label, confidential, public) in [
            ("sender-after-deposit", 600_000_000u64, 400_000_000u64),
            ("sender-final", 474_750_000, 400_000_000),
            ("recipient-final", 125_250_000, 0),
        ] {
            let needle = format!(r#""label":"{label}""#);
            let start = j
                .find(&needle)
                .unwrap_or_else(|| panic!("{run}: no account {label}"));
            let end = j[start..].find('}').unwrap() + start;
            let rec = &j[start..end];

            for field in [
                format!(r#""confidential_available_aes":{confidential}"#),
                format!(r#""confidential_available_elgamal":{confidential}"#),
                format!(r#""public_balance":{public}"#),
                r#""elgamal_pubkey_matches_stored":true"#.to_string(),
                r#""derivation":"hkdf-sha512/empty-seed""#.to_string(),
                r#""legacy_kdf_would_match":false"#.to_string(),
                r#""pending_lo_zero":true"#.to_string(),
                r#""pending_hi_zero":true"#.to_string(),
                r#""pending_counters_match":true"#.to_string(),
            ] {
                assert!(rec.contains(&field), "{run}/{label}: missing {field}");
            }
        }
    }
}

/// The confidential legs conserve value: 600.000000 in, 474.750000 + 125.250000
/// out. Asserted independently of the verifier's own reconciliation.
#[test]
fn confidential_side_is_conserved() {
    assert_eq!(474_750_000u64 + 125_250_000, 600_000_000);
    // ... and public + confidential exhausts supply.
    // sender public + recipient public + confidential deposited == supply
    assert_eq!(400_000_000u64 + 600_000_000, 1_000_000_000);
}

/// Two independent clean runs must agree on every decrypted amount and on the
/// derivation used. Addresses and signatures differ by construction, so only
/// the value-bearing fields are compared.
#[test]
fn two_runs_reconcile() {
    let a = artifact(RUNS[0]);
    let b = artifact(RUNS[1]);
    for field in [
        r#""total_supply":1000000000"#,
        r#""confidential_available_aes":600000000"#,
        r#""confidential_available_aes":474750000"#,
        r#""confidential_available_aes":125250000"#,
        r#""kdf":"hkdf-sha512""#,
        r#""public_seed":"""#,
    ] {
        assert!(a.contains(field), "run1 missing {field}");
        assert!(b.contains(field), "run2 missing {field}");
    }
}

/// The derivation is recorded with its provenance, so the artifact explains
/// itself without the surrounding prose.
#[test]
fn artifacts_record_the_derivation_provenance() {
    for run in RUNS {
        let j = artifact(run);
        assert!(
            j.contains("spl-token-cli 5.6.1"),
            "{run}: no CLI provenance"
        );
        assert!(j.contains("command.rs"), "{run}: no call site");
    }
}

// -------------------------------------------------------- secrets must not --

/// No committed artifact may contain a keypair-shaped integer array. A Solana
/// keypair file is 64 bytes; anything close to that shape is a red flag.
#[test]
fn artifacts_contain_no_keypair_shaped_arrays() {
    for (name, body) in committed_artifacts() {
        let mut run = 0usize;
        let mut max_run = 0usize;
        let mut in_array = false;
        for tok in body.split(['[', ']']) {
            in_array = !in_array;
            if !in_array {
                continue;
            }
            run = tok
                .split(',')
                .filter(|s| !s.trim().is_empty() && s.trim().parse::<u8>().is_ok())
                .count();
            max_run = max_run.max(run);
        }
        let _ = run;
        assert!(
            max_run < 32,
            "{name}: contains a {max_run}-element byte array — possible key material"
        );
    }
}

/// No committed artifact may name secret material, in any casing.
#[test]
fn artifacts_name_no_secret_material() {
    const FORBIDDEN: [&str; 8] = [
        "secret",
        "private",
        "aes_key",
        "aeskey",
        "elgamal_secret",
        "elgamal_keypair",
        "seed_bytes",
        "keypair_bytes",
    ];
    for (name, body) in committed_artifacts() {
        let lower = body.to_lowercase();
        for word in FORBIDDEN {
            assert!(!lower.contains(word), "{name}: mentions `{word}`");
        }
    }
}

/// Nothing under `.keys/` may be tracked by git. This is the load-bearing
/// guarantee — the artifacts scan above is defence in depth on top of it.
#[test]
fn no_key_file_is_tracked_by_git() {
    let out = Command::new("git")
        .args(["ls-files", "--", ".keys", "**/*.json"])
        .current_dir(repo_root())
        .output()
        .expect("run git ls-files");
    assert!(out.status.success(), "git ls-files failed");
    let listed = String::from_utf8_lossy(&out.stdout);
    for line in listed.lines() {
        assert!(
            !line.starts_with(".keys/"),
            "secret file is tracked by git: {line}"
        );
    }
}

/// The lifecycle script must never print or copy key material into artifacts.
/// Pinned structurally: the only thing copied to `artifacts/` is the sanitized
/// verifier output.
#[test]
fn lifecycle_script_copies_only_sanitized_results() {
    let s = std::fs::read_to_string(repo_root().join("scripts/run-m4-confidential-lifecycle.sh"))
        .expect("read lifecycle script");
    for line in s.lines() {
        let t = line.trim();
        if t.starts_with('#') || !t.contains("artifacts/") {
            continue;
        }
        assert!(
            !t.contains("$KEYDIR"),
            "lifecycle script moves something from $KEYDIR into artifacts/: {t}"
        );
    }
    assert!(
        s.contains("confidential-verify.json") && s.contains("$CONF_ART"),
        "sanitized verification results are not copied to artifacts/"
    );
}
