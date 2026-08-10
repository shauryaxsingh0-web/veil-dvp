//! Phase A capability probe: is the ZK ElGamal Proof program actually *invocable*?
//!
//! **The lesson this file encodes.** Checking that the program account exists
//! and is `executable` proves nothing — devnet shows exactly that for a program
//! whose feature accounts read as disabled. Neither does reading feature-gate
//! accounts: the `disable_zk_elgamal_proof_program` feature is activated on
//! every public cluster and `reenable_...` has never been activated, yet the
//! program demonstrably runs on devnet.
//!
//! The only sound probe is to invoke it and look at the logs. A registered
//! builtin logs `invoke [1]` and rejects bad input with `InvalidInstructionData`.
//! An unregistered one never logs an invoke at all.

use anchor_lang::solana_program::instruction::Instruction;
use veil_tests::TestEnv;

fn zk_program_id() -> anchor_lang::prelude::Pubkey {
    solana_sdk_ids::zk_elgamal_proof_program::ID
}

/// Invoke the ZK ElGamal program with deliberately invalid data.
///
/// Distinguishes "registered and running" from "not registered" without needing
/// to generate a proof.
#[test]
fn zk_elgamal_program_is_invocable_locally() {
    let mut env = TestEnv::new();
    let payer = env.actor(10);

    let ix = Instruction {
        program_id: zk_program_id(),
        accounts: vec![],
        data: vec![0xFF], // not a valid ZK instruction discriminant
    };

    let err = env
        .send(&[ix], &payer, &[])
        .expect_err("invalid instruction data must fail");

    let logs = err.meta.logs.join("\n");
    println!(
        "--- ZK ElGamal probe logs ---\n{logs}\n--- err: {:?}",
        err.err
    );

    assert!(
        logs.contains(&format!("Program {} invoke", zk_program_id())),
        "the program never logged an invoke, so it is NOT a registered builtin \
         in this environment. logs:\n{logs}"
    );
    assert!(
        format!("{:?}", err.err).contains("InvalidInstructionData"),
        "expected the program to reject the data itself, got {:?}",
        err.err
    );
}
