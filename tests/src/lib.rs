//! Shared fixtures for the Veil DvP test suite.
//!
//! Tests run against [LiteSVM], an in-process Solana VM. It executes the real
//! compiled `.so` bytecode — the same artifact that gets deployed — but without
//! a validator, RPC, or network. That makes the adversarial suite fast enough
//! to run on every save, and lets us do things a validator will not, such as
//! moving the clock forward to test expiry.
//!
//! What LiteSVM does **not** give us is the real runtime's behaviour around
//! native programs and cluster features. Anything touching the ZK ElGamal proof
//! program is therefore tested against a validator instead — see
//! `tests/confidential/`.
//!
//! [LiteSVM]: https://github.com/LiteSVM/litesvm

use anchor_lang::prelude::Pubkey;
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_signer::Signer;

/// Directory holding the compiled program artifacts.
///
/// `anchor build` writes to `<workspace>/target/deploy`. This crate lives at
/// `<workspace>/tests`, so the artifacts are one level up.
fn deploy_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("target")
        .join("deploy")
}

/// Read a compiled program, with an error message that tells you the fix.
pub fn program_bytes(name: &str) -> Vec<u8> {
    let path = deploy_dir().join(format!("{name}.so"));
    std::fs::read(&path).unwrap_or_else(|e| {
        panic!(
            "could not read {}: {e}\n\
             \n\
             The test suite runs the real compiled bytecode, so the programs must be\n\
             built first. Run:\n\
             \n    anchor build\n",
            path.display()
        )
    })
}

/// A funded keypair.
pub fn funded_keypair(svm: &mut LiteSVM, lamports: u64) -> Keypair {
    let kp = Keypair::new();
    svm.airdrop(&kp.pubkey(), lamports).expect("airdrop failed");
    kp
}

/// One SOL in lamports.
pub const SOL: u64 = 1_000_000_000;

/// A LiteSVM instance with both Veil DvP programs loaded.
pub struct TestEnv {
    pub svm: LiteSVM,
    pub settlement_program: Pubkey,
    pub hook_program: Pubkey,
}

impl TestEnv {
    pub fn new() -> Self {
        let mut svm = LiteSVM::new();

        let settlement_program = veil_settlement::ID;
        let hook_program = eligibility_hook::ID;

        svm.add_program(settlement_program, &program_bytes("veil_settlement"))
            .expect("failed to load veil_settlement");
        svm.add_program(hook_program, &program_bytes("eligibility_hook"))
            .expect("failed to load eligibility_hook");

        Self {
            svm,
            settlement_program,
            hook_program,
        }
    }

    /// Airdrop and return a fresh signer.
    pub fn actor(&mut self, sol: u64) -> Keypair {
        funded_keypair(&mut self.svm, sol * SOL)
    }
}

impl Default for TestEnv {
    fn default() -> Self {
        Self::new()
    }
}

/// A deterministic 32-byte cluster domain for tests.
///
/// Real deployments use the cluster genesis hash. Tests need a fixed value so
/// that expected `terms_hash` values are stable across runs.
pub const TEST_CLUSTER_DOMAIN: [u8; 32] = *b"veil-dvp-test-cluster-domain-00\0";
