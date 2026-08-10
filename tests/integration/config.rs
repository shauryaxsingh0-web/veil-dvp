//! Milestone 0 integration tests: protocol configuration.
//!
//! These execute the real compiled `veil_settlement.so` inside LiteSVM. If
//! these pass, the whole toolchain is proven end to end: Anchor built the
//! program, the instruction encoding matches what the program expects, and the
//! account layout round-trips.

use anchor_lang::{
    solana_program::instruction::Instruction, AccountDeserialize, InstructionData, ToAccountMetas,
};
use solana_signer::Signer;
use veil_tests::{
    dvp::{config_pda, initialize_config_ix},
    TestEnv, TEST_CLUSTER_DOMAIN,
};

use veil_settlement::state::Config;

fn read_config(env: &TestEnv) -> Config {
    let account = env
        .svm
        .get_account(&config_pda())
        .expect("config account does not exist");
    let mut data: &[u8] = &account.data;
    Config::try_deserialize(&mut data).expect("config failed to deserialize")
}

fn set_paused_ix(admin: &anchor_lang::prelude::Pubkey, paused: bool) -> Instruction {
    Instruction::new_with_bytes(
        veil_settlement::ID,
        &veil_settlement::instruction::SetPaused { paused }.data(),
        veil_settlement::accounts::SetPaused {
            admin: *admin,
            config: config_pda(),
        }
        .to_account_metas(None),
    )
}

#[test]
fn initialize_config_writes_expected_state() {
    let mut env = TestEnv::new();
    let admin = env.actor(10);

    env.send(&[initialize_config_ix(&admin.pubkey())], &admin, &[])
        .expect("initialize_config should succeed");

    let config = read_config(&env);
    let (_, expected_bump) = anchor_lang::prelude::Pubkey::find_program_address(
        &[veil_settlement::constants::CONFIG_SEED],
        &veil_settlement::ID,
    );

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
/// already holds an account and `init` refuses to overwrite it — otherwise an
/// attacker could reset the admin.
#[test]
fn initialize_config_is_not_repeatable() {
    let mut env = TestEnv::new();
    let admin = env.actor(10);

    env.send(&[initialize_config_ix(&admin.pubkey())], &admin, &[])
        .expect("first initialize_config should succeed");

    assert!(
        env.send(&[initialize_config_ix(&admin.pubkey())], &admin, &[])
            .is_err(),
        "re-initialising the config must fail"
    );
}

/// INV-04: only the recorded admin may pause the protocol.
#[test]
fn set_paused_rejects_non_admin() {
    let mut env = TestEnv::new();
    let admin = env.actor(10);
    let attacker = env.actor(10);

    env.send(&[initialize_config_ix(&admin.pubkey())], &admin, &[])
        .expect("initialize_config should succeed");

    assert!(
        env.send(&[set_paused_ix(&attacker.pubkey(), true)], &attacker, &[])
            .is_err(),
        "a non-admin must not be able to pause the protocol"
    );
    assert!(!read_config(&env).paused, "protocol must remain unpaused");

    env.send(&[set_paused_ix(&admin.pubkey(), true)], &admin, &[])
        .expect("admin should be able to pause");
    assert!(read_config(&env).paused, "protocol should now be paused");
}
