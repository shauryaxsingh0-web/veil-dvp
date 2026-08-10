//! Milestone 0 integration tests: protocol configuration.
//!
//! These execute the real compiled `veil_settlement.so` inside LiteSVM. If
//! these pass, the whole toolchain is proven end to end: Anchor built the
//! program, the IDL-derived instruction encoding matches what the program
//! expects, and the account layout round-trips.

use anchor_lang::{
    prelude::Pubkey, solana_program::instruction::Instruction, AccountDeserialize, InstructionData,
    ToAccountMetas,
};
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;
use veil_tests::{TestEnv, TEST_CLUSTER_DOMAIN};

use veil_settlement::{constants::CONFIG_SEED, state::Config};

fn config_pda() -> (Pubkey, u8) {
    Pubkey::find_program_address(&[CONFIG_SEED], &veil_settlement::ID)
}

/// Build, sign and send a single-instruction transaction.
///
/// The error is boxed because `FailedTransactionMetadata` carries the full
/// transaction log and is several hundred bytes — returning it by value would
/// bloat every `Result` in the suite.
fn send(
    env: &mut TestEnv,
    ix: Instruction,
    payer: &solana_keypair::Keypair,
) -> Result<(), Box<litesvm::types::FailedTransactionMetadata>> {
    let blockhash = env.svm.latest_blockhash();
    let msg = Message::new_with_blockhash(&[ix], Some(&payer.pubkey()), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &[payer])
        .expect("failed to sign transaction");
    env.svm.send_transaction(tx).map(|_| ()).map_err(Box::new)
}

fn initialize_config_ix(admin: &Pubkey) -> Instruction {
    let (config, _) = config_pda();
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::InitializeConfig {
            cluster_domain: TEST_CLUSTER_DOMAIN,
        }
        .data(),
        veil_settlement::accounts::InitializeConfig {
            admin: *admin,
            config,
            system_program: anchor_lang::solana_program::system_program::ID,
        }
        .to_account_metas(None),
    )
}

fn read_config(env: &TestEnv) -> Config {
    let (config_key, _) = config_pda();
    let account = env
        .svm
        .get_account(&config_key)
        .expect("config account does not exist");
    let mut data: &[u8] = &account.data;
    Config::try_deserialize(&mut data).expect("config failed to deserialize")
}

#[test]
fn initialize_config_writes_expected_state() {
    let mut env = TestEnv::new();
    let admin = env.actor(10);

    send(&mut env, initialize_config_ix(&admin.pubkey()), &admin)
        .expect("initialize_config should succeed");

    let config = read_config(&env);
    let (_, expected_bump) = config_pda();

    assert_eq!(config.admin, admin.pubkey());
    assert_eq!(config.cluster_domain, TEST_CLUSTER_DOMAIN);
    assert_eq!(
        config.version,
        veil_settlement::constants::CONFIG_SCHEMA_VERSION
    );
    assert!(!config.paused);
    assert_eq!(config.quotes_created, 0);
    assert_eq!(config.quotes_settled, 0);
    assert_eq!(config.quotes_cancelled, 0);
    // INV-11: the stored bump must be the canonical one Anchor derived.
    assert_eq!(config.bump, expected_bump);
}

/// The config is a singleton. Initialising twice must fail, because the PDA
/// already holds an account and `init` refuses to overwrite it.
#[test]
fn initialize_config_is_not_repeatable() {
    let mut env = TestEnv::new();
    let admin = env.actor(10);

    send(&mut env, initialize_config_ix(&admin.pubkey()), &admin)
        .expect("first initialize_config should succeed");

    let second = send(&mut env, initialize_config_ix(&admin.pubkey()), &admin);
    assert!(
        second.is_err(),
        "re-initialising the config must fail, otherwise an attacker could reset the admin"
    );
}

/// INV-04: only the recorded admin may pause the protocol.
#[test]
fn set_paused_rejects_non_admin() {
    let mut env = TestEnv::new();
    let admin = env.actor(10);
    let attacker = env.actor(10);

    send(&mut env, initialize_config_ix(&admin.pubkey()), &admin)
        .expect("initialize_config should succeed");

    let (config, _) = config_pda();

    let attacker_ix = Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::SetPaused { paused: true }.data(),
        veil_settlement::accounts::SetPaused {
            admin: attacker.pubkey(),
            config,
        }
        .to_account_metas(None),
    );

    let result = send(&mut env, attacker_ix, &attacker);
    assert!(
        result.is_err(),
        "a non-admin must not be able to pause the protocol"
    );
    assert!(!read_config(&env).paused, "protocol must remain unpaused");

    // ...and the real admin still can.
    let admin_ix = Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::SetPaused { paused: true }.data(),
        veil_settlement::accounts::SetPaused {
            admin: admin.pubkey(),
            config,
        }
        .to_account_metas(None),
    );
    send(&mut env, admin_ix, &admin).expect("admin should be able to pause");
    assert!(read_config(&env).paused, "protocol should now be paused");
}
