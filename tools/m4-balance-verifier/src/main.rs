//! CLI wrapper around `m4_balance_verifier`. See the library docs for the
//! derivation story and the secrecy guarantees.

use std::fmt::Write as _;
use std::process::exit;

use m4_balance_verifier::{
    corrupt_ciphertext, load_keypair, mint_supply, parse_manifest, rejects, rejects_elgamal,
    verify_account, Ciphertext, VerifyError, CLI_PUBLIC_SEED,
};
use solana_keypair::Keypair;
use solana_signer::Signer;

fn fatal(msg: &str) -> ! {
    eprintln!("FATAL: {msg}");
    exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: m4-balance-verifier <manifest.tsv> [--json <out.json>]");
        exit(2);
    }
    let raw = std::fs::read_to_string(&args[1])
        .unwrap_or_else(|e| fatal(&format!("read {}: {e}", args[1])));
    let manifest = parse_manifest(&raw).unwrap_or_else(|e| fatal(&e));
    let json_out = args
        .iter()
        .position(|a| a == "--json")
        .and_then(|i| args.get(i + 1))
        .cloned();

    let mut failures = 0usize;
    let mut check = |name: &str, ok: bool| {
        println!("  {:<34} {}", name, if ok { "PASS" } else { "FAIL" });
        if !ok {
            failures += 1;
        }
    };

    // ------------------------------------------------------------- supply --
    let mint_data = std::fs::read(&manifest.mint_snapshot)
        .unwrap_or_else(|e| fatal(&format!("read {}: {e}", manifest.mint_snapshot)));
    let supply = mint_supply(&mint_data).unwrap_or_else(|_| fatal("unpack mint snapshot"));
    println!("mint supply={supply} expected={}", manifest.expect_supply);
    check("total_supply", supply == manifest.expect_supply);

    // ----------------------------------------------------------- accounts --
    let mut loaded: Vec<(Keypair, String, Vec<u8>, u64)> = Vec::new();
    let mut json_accounts = String::new();

    for spec in &manifest.accounts {
        let kp = load_keypair(&spec.keypair).unwrap_or_else(|e| fatal(&e));
        let data = std::fs::read(&spec.snapshot)
            .unwrap_or_else(|e| fatal(&format!("read {}: {e}", spec.snapshot)));

        println!("\n[{}] {}", spec.label, spec.ata);
        let v = match verify_account(&kp, &data) {
            Ok(v) => v,
            Err(VerifyError::ElGamalPubkeyMismatch { legacy_would_match }) => fatal(&format!(
                "derived ElGamal pubkey != stored elgamal_pubkey for {}\n       \
                 legacy-KDF compatibility diagnostic: would_match={legacy_would_match}",
                spec.ata
            )),
            Err(e) => fatal(&format!("verify {}: {e:?}", spec.label)),
        };

        println!(
            "  confidential aes={} elgamal={:?} expected={}   public={} expected={}",
            v.aes_available,
            v.elgamal_available,
            spec.expect_confidential,
            v.public_balance,
            spec.expect_public
        );
        check(
            "confidential_aes_decrypt",
            v.aes_available == spec.expect_confidential,
        );
        check(
            "confidential_elgamal_decrypt",
            v.elgamal_available == Some(spec.expect_confidential),
        );
        check(
            "aes_elgamal_agree",
            v.elgamal_available == Some(v.aes_available),
        );
        check("public_balance", v.public_balance == spec.expect_public);
        check("elgamal_pubkey_matches_stored", v.elgamal_pubkey_matches);
        check("derivation_is_current_hkdf", !v.legacy_would_match);
        check("pending_lo_zero", v.pending_lo_zero);
        check("pending_hi_zero", v.pending_hi_zero);
        check("pending_counters_match", v.counters_match);
        check("confidential_approved", v.approved);

        let _ = write!(
            json_accounts,
            "{}{{\"label\":\"{}\",\"token_account\":\"{}\",\"owner\":\"{}\",\
             \"confidential_available_aes\":{},\"confidential_available_elgamal\":{},\
             \"public_balance\":{},\"elgamal_pubkey_matches_stored\":{},\
             \"derivation\":\"hkdf-sha512/empty-seed\",\"legacy_kdf_would_match\":{},\
             \"pending_lo_zero\":{},\"pending_hi_zero\":{},\"pending_counters_match\":{}}}",
            if json_accounts.is_empty() { "" } else { "," },
            spec.label,
            spec.ata,
            kp.pubkey(),
            v.aes_available,
            v.elgamal_available
                .map(|x| x.to_string())
                .unwrap_or_else(|| "null".into()),
            v.public_balance,
            v.elgamal_pubkey_matches,
            v.legacy_would_match,
            v.pending_lo_zero,
            v.pending_hi_zero,
            v.counters_match
        );

        loaded.push((kp, spec.ata.clone(), data, v.aes_available));
    }

    // --------------------------------------------------- negative controls --
    println!("\nnegative controls");
    let (a_kp, a_ata, a_data, a_truth) = loaded
        .first()
        .unwrap_or_else(|| fatal("manifest has no ACCOUNT records"));
    let other = loaded.iter().find(|(_, p, _, _)| p != a_ata);

    let stranger = Keypair::new();
    let bogus_seed = solana_pubkey::Pubkey::new_unique();
    // Corrupt the ciphertext FIELDS, not the tail of the buffer: the last byte
    // of a Token-2022 snapshot is `actual_pending_balance_credit_counter`, so a
    // last-byte flip leaves both ciphertexts intact and tests nothing.
    let altered_aes = corrupt_ciphertext(a_data, Ciphertext::Aes)
        .unwrap_or_else(|| fatal("could not corrupt AES ciphertext"));
    let altered_eg = corrupt_ciphertext(a_data, Ciphertext::ElGamal)
        .unwrap_or_else(|| fatal("could not corrupt ElGamal ciphertext"));

    check(
        "wrong_signer",
        rejects(&stranger, CLI_PUBLIC_SEED, a_data, *a_truth),
    );
    check(
        "incorrect_nonempty_seed",
        rejects(a_kp, bogus_seed.as_ref(), a_data, *a_truth),
    );
    check(
        "altered_aes_ciphertext",
        rejects(a_kp, CLI_PUBLIC_SEED, &altered_aes, *a_truth),
    );
    check(
        "altered_elgamal_ciphertext",
        rejects_elgamal(a_kp, CLI_PUBLIC_SEED, &altered_eg, *a_truth),
    );
    check(
        "malformed_snapshot",
        rejects(a_kp, CLI_PUBLIC_SEED, &[0u8; 16], *a_truth),
    );
    match other {
        Some((_, _, o_data, o_truth)) => check(
            "signer_a_vs_account_b",
            rejects(a_kp, CLI_PUBLIC_SEED, o_data, *o_truth),
        ),
        None => check("signer_a_vs_account_b", false),
    }

    if let Some(path) = json_out {
        let body = format!(
            "{{\"schema\":\"veil-dvp/m4-confidential-verification/1\",\
             \"derivation\":{{\"kdf\":\"hkdf-sha512\",\"public_seed\":\"\",\
             \"source\":\"spl-token-cli 5.6.1 src/command.rs:4193,4866,4952,4994\"}},\
             \"total_supply\":{},\"accounts\":[{}],\"result\":\"{}\"}}\n",
            supply,
            json_accounts,
            if failures == 0 { "ALL PASS" } else { "FAILED" }
        );
        std::fs::write(&path, body).unwrap_or_else(|e| fatal(&format!("write {path}: {e}")));
        println!("\nsanitized results written to {path}");
    }

    println!(
        "\nCONFIDENTIAL VERIFICATION: {}",
        if failures == 0 { "ALL PASS" } else { "FAILED" }
    );
    exit(if failures == 0 { 0 } else { 1 });
}
