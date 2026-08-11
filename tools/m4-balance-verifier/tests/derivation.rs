//! Automated gates for the confidential-balance verifier.
//!
//! These are self-contained: every fixture is synthesised in-process from an
//! ephemeral keypair. **No keypair, snapshot or other secret material is
//! committed to the repository**, and nothing here reads from `.keys/`.
//!
//! What they cannot prove is that `spl-token-cli 5.6.1` uses this derivation —
//! only that the verifier implements it correctly and rejects everything else.
//! The CLI-compatibility claim is proved end to end by
//! `scripts/run-m4-confidential-lifecycle.sh`, which decrypts ciphertexts the
//! real CLI wrote and fails the run if any expected amount is wrong.

use m4_balance_verifier::{
    corrupt_ciphertext, legacy_pubkey_matches, mint_supply, parse_manifest, rejects,
    rejects_elgamal, verify_account, Ciphertext, VerifyError, CLI_PUBLIC_SEED,
};
use solana_keypair::Keypair;
use solana_pubkey::Pubkey;
use solana_signer::Signer;
use solana_zk_sdk::encryption::derivation::{
    confidential_derivation_message, derive_confidential_keys, HKDF_SALT,
};
use spl_token_2022_interface::{
    extension::{
        confidential_transfer::ConfidentialTransferAccount, BaseStateWithExtensionsMut,
        ExtensionType, StateWithExtensionsMut,
    },
    state::{Account as TokenAccountState, AccountState, Mint as MintState},
};

/// Build a Token-2022 account snapshot with a `ConfidentialTransferAccount`
/// extension, keyed exactly the way `spl-token-cli 5.6.1` keys one.
///
/// `kdf` selects which derivation writes the `elgamal_pubkey`, so a test can
/// synthesise a legacy-provisioned account and assert the verifier refuses it.
fn make_account(
    owner: &Keypair,
    mint: &Pubkey,
    confidential: u64,
    public: u64,
    seed: &[u8],
    legacy: bool,
) -> Vec<u8> {
    let len = ExtensionType::try_calculate_account_len::<TokenAccountState>(&[
        ExtensionType::ConfidentialTransferAccount,
    ])
    .unwrap();
    let mut buf = vec![0u8; len];
    let mut state = StateWithExtensionsMut::<TokenAccountState>::unpack_uninitialized(&mut buf)
        .expect("uninitialized");

    let (elgamal, ae_key) = derive_confidential_keys(owner, seed).expect("derive");
    let stored_pubkey = if legacy {
        #[allow(deprecated)]
        let eg =
            solana_zk_sdk::encryption::elgamal::ElGamalKeypair::new_from_signer_legacy(owner, seed)
                .expect("legacy derive");
        (*eg.pubkey()).into()
    } else {
        (*elgamal.pubkey()).into()
    };

    {
        let ext = state
            .init_extension::<ConfidentialTransferAccount>(true)
            .expect("init ext");
        ext.approved = true.into();
        ext.elgamal_pubkey = stored_pubkey;
        ext.available_balance = elgamal.pubkey().encrypt_u64(confidential).into();
        ext.decryptable_available_balance = ae_key.encrypt(confidential).into();
        ext.allow_confidential_credits = true.into();
        ext.allow_non_confidential_credits = true.into();
        ext.pending_balance_credit_counter = 0u64.into();
        ext.maximum_pending_balance_credit_counter = 65536u64.into();
        ext.expected_pending_balance_credit_counter = 1u64.into();
        ext.actual_pending_balance_credit_counter = 1u64.into();
    }

    state.base = TokenAccountState {
        mint: *mint,
        owner: owner.pubkey(),
        amount: public,
        state: AccountState::Initialized,
        ..Default::default()
    };
    state.pack_base();
    state.init_account_type().expect("account type");
    buf
}

fn make_mint(supply: u64) -> Vec<u8> {
    let len = ExtensionType::try_calculate_account_len::<MintState>(&[]).unwrap();
    let mut buf = vec![0u8; len];
    let mut state =
        StateWithExtensionsMut::<MintState>::unpack_uninitialized(&mut buf).expect("uninit mint");
    state.base = MintState {
        supply,
        decimals: 6,
        is_initialized: true,
        ..Default::default()
    };
    state.pack_base();
    buf
}

// ------------------------------------------------------------- derivation --

/// The canonical derivation message for the CLI's seed is the bare protocol
/// salt. This is what makes "empty seed" a specific, checkable claim rather
/// than a guess.
#[test]
fn empty_seed_message_is_bare_salt() {
    assert_eq!(CLI_PUBLIC_SEED, b"");
    assert_eq!(confidential_derivation_message(CLI_PUBLIC_SEED), HKDF_SALT);
    assert_eq!(HKDF_SALT, b"solana-conf-bal/v1");
}

#[test]
fn empty_seed_derivation_is_deterministic() {
    let kp = Keypair::new();
    let (a_eg, a_ae) = derive_confidential_keys(&kp, CLI_PUBLIC_SEED).unwrap();
    let (b_eg, b_ae) = derive_confidential_keys(&kp, CLI_PUBLIC_SEED).unwrap();
    assert_eq!(a_eg.pubkey(), b_eg.pubkey());
    // Two independent derivations must produce interchangeable AES keys.
    assert_eq!(b_ae.decrypt(&a_ae.encrypt(7)), Some(7));
}

/// The empty seed is not interchangeable with the token-account address — the
/// assumption that sank the previous two attempts.
#[test]
fn empty_seed_differs_from_token_account_seed() {
    let kp = Keypair::new();
    let ata = Pubkey::new_unique();
    let (empty, _) = derive_confidential_keys(&kp, CLI_PUBLIC_SEED).unwrap();
    let (by_ata, _) = derive_confidential_keys(&kp, ata.as_ref()).unwrap();
    assert_ne!(empty.pubkey(), by_ata.pubkey());
}

/// HKDF and the deprecated pre-migration KDF disagree even on identical input,
/// which is why the migration was invisible until the pubkeys were compared.
#[test]
fn hkdf_and_legacy_kdf_disagree() {
    let kp = Keypair::new();
    let mint = Pubkey::new_unique();
    let data = make_account(&kp, &mint, 1, 0, CLI_PUBLIC_SEED, false);
    let v = verify_account(&kp, &data).expect("hkdf account verifies");
    assert!(v.elgamal_pubkey_matches);
    assert!(
        !v.legacy_would_match,
        "legacy KDF must not reproduce a current-KDF account"
    );
}

// ------------------------------------------------------------ decryption --

#[test]
fn decrypts_exact_amounts_and_matches_stored_pubkey() {
    let mint = Pubkey::new_unique();
    // The three amounts this milestone actually asserts on chain.
    for (confidential, public) in [
        (600_000_000u64, 400_000_000u64),
        (474_750_000, 400_000_000),
        (125_250_000, 0),
    ] {
        let kp = Keypair::new();
        let data = make_account(&kp, &mint, confidential, public, CLI_PUBLIC_SEED, false);
        let v = verify_account(&kp, &data).expect("verifies");
        assert_eq!(v.aes_available, confidential, "AES plaintext");
        assert_eq!(
            v.elgamal_available,
            Some(confidential),
            "ElGamal plaintext must agree with AES"
        );
        assert_eq!(v.public_balance, public);
        assert!(v.elgamal_pubkey_matches);
        assert!(v.pending_lo_zero && v.pending_hi_zero);
        assert!(v.counters_match);
        assert!(v.approved);
    }
}

#[test]
fn mint_supply_is_read_exactly() {
    assert_eq!(
        mint_supply(&make_mint(1_000_000_000)).unwrap(),
        1_000_000_000
    );
}

// ------------------------------------------------------ negative controls --

#[test]
fn control_wrong_signer() {
    let kp = Keypair::new();
    let mint = Pubkey::new_unique();
    let data = make_account(&kp, &mint, 474_750_000, 400_000_000, CLI_PUBLIC_SEED, false);
    let stranger = Keypair::new();
    assert!(rejects(&stranger, CLI_PUBLIC_SEED, &data, 474_750_000));
    assert!(matches!(
        verify_account(&stranger, &data),
        Err(VerifyError::NotOwner)
    ));
}

#[test]
fn control_incorrect_nonempty_seed() {
    let kp = Keypair::new();
    let mint = Pubkey::new_unique();
    let data = make_account(&kp, &mint, 474_750_000, 400_000_000, CLI_PUBLIC_SEED, false);
    assert!(rejects(
        &kp,
        Pubkey::new_unique().as_ref(),
        &data,
        474_750_000
    ));
    // ... including the specific wrong seed the previous attempts assumed.
    assert!(rejects(&kp, mint.as_ref(), &data, 474_750_000));
}

#[test]
fn control_altered_aes_ciphertext() {
    let kp = Keypair::new();
    let mint = Pubkey::new_unique();
    let data = make_account(&kp, &mint, 474_750_000, 400_000_000, CLI_PUBLIC_SEED, false);
    let bad = corrupt_ciphertext(&data, Ciphertext::Aes).expect("corrupt");
    assert!(rejects(&kp, CLI_PUBLIC_SEED, &bad, 474_750_000));
}

#[test]
fn control_altered_elgamal_ciphertext() {
    let kp = Keypair::new();
    let mint = Pubkey::new_unique();
    let data = make_account(&kp, &mint, 474_750_000, 400_000_000, CLI_PUBLIC_SEED, false);
    let bad = corrupt_ciphertext(&data, Ciphertext::ElGamal).expect("corrupt");
    assert!(rejects_elgamal(&kp, CLI_PUBLIC_SEED, &bad, 474_750_000));
    // The AES cache still decrypts, which is precisely why the ElGamal
    // cross-check earns its place: a client could write a truthful-looking
    // cache over a ciphertext that says something else.
    assert!(!rejects(&kp, CLI_PUBLIC_SEED, &bad, 474_750_000));
}

/// Corrupting the tail of the snapshot hits the pending-counter trailer, not a
/// ciphertext. Pinned as a test so nobody "simplifies" the controls back to a
/// last-byte flip and believes they are testing decryption.
#[test]
fn last_byte_flip_does_not_touch_any_ciphertext() {
    let kp = Keypair::new();
    let mint = Pubkey::new_unique();
    let mut data = make_account(&kp, &mint, 474_750_000, 400_000_000, CLI_PUBLIC_SEED, false);
    *data.last_mut().unwrap() ^= 0xFF;
    assert!(!rejects(&kp, CLI_PUBLIC_SEED, &data, 474_750_000));
    assert!(!rejects_elgamal(&kp, CLI_PUBLIC_SEED, &data, 474_750_000));
}

#[test]
fn control_signer_a_against_account_b() {
    let mint = Pubkey::new_unique();
    let a = Keypair::new();
    let b = Keypair::new();
    let b_data = make_account(&b, &mint, 125_250_000, 0, CLI_PUBLIC_SEED, false);
    assert!(rejects(&a, CLI_PUBLIC_SEED, &b_data, 125_250_000));
    assert!(matches!(
        verify_account(&a, &b_data),
        Err(VerifyError::NotOwner)
    ));
}

#[test]
fn control_malformed_snapshot() {
    let kp = Keypair::new();
    assert!(rejects(&kp, CLI_PUBLIC_SEED, &[0u8; 16], 1));
    assert!(matches!(
        verify_account(&kp, &[0u8; 16]),
        Err(VerifyError::Unpack)
    ));
    assert!(mint_supply(&[0u8; 3]).is_err());
}

/// A legacy-provisioned account must be **reported and refused**, never silently
/// accepted by falling back to the deprecated KDF.
#[test]
fn legacy_provisioned_account_is_refused_not_accepted() {
    let kp = Keypair::new();
    let mint = Pubkey::new_unique();
    let data = make_account(&kp, &mint, 474_750_000, 400_000_000, CLI_PUBLIC_SEED, true);
    match verify_account(&kp, &data) {
        Err(VerifyError::ElGamalPubkeyMismatch { legacy_would_match }) => {
            assert!(
                legacy_would_match,
                "diagnostic should identify the legacy KDF as the writer"
            );
        }
        other => panic!("expected refusal with a legacy diagnostic, got {other:?}"),
    }
}

#[test]
fn legacy_diagnostic_does_not_false_positive() {
    let kp = Keypair::new();
    let mint = Pubkey::new_unique();
    let data = make_account(&kp, &mint, 1, 0, CLI_PUBLIC_SEED, false);
    let state =
        spl_token_2022_interface::extension::StateWithExtensions::<TokenAccountState>::unpack(
            &data,
        )
        .unwrap();
    let ext = {
        use spl_token_2022_interface::extension::BaseStateWithExtensions;
        state
            .get_extension::<ConfidentialTransferAccount>()
            .unwrap()
    };
    assert!(!legacy_pubkey_matches(
        &kp,
        CLI_PUBLIC_SEED,
        &ext.elgamal_pubkey
    ));
}

// --------------------------------------------------------------- manifest --

#[test]
fn manifest_round_trips() {
    let m = parse_manifest(
        "# comment\n\
         MINT\tmint.bin\t1000000000\n\
         \n\
         ACCOUNT\tsender\ts.json\tSSS\ts.bin\t474750000\t400000000\n\
         ACCOUNT\trecipient\tr.json\tRRR\tr.bin\t125250000\t0\n",
    )
    .expect("parses");
    assert_eq!(m.expect_supply, 1_000_000_000);
    assert_eq!(m.mint_snapshot, "mint.bin");
    assert_eq!(m.accounts.len(), 2);
    assert_eq!(m.accounts[1].expect_confidential, 125_250_000);
    assert_eq!(m.accounts[1].expect_public, 0);
}

#[test]
fn manifest_rejects_garbage() {
    assert!(parse_manifest("ACCOUNT\tonly\ttwo\n").is_err());
    assert!(parse_manifest("MINT\tm.bin\tnot-a-number\n").is_err());
    assert!(parse_manifest("ACCOUNT\ta\tb\tc\td\t1\t2\n").is_err()); // no MINT record
}
