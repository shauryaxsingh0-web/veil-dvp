//! Shared fixtures for the Veil DvP test suite.
//!
//! Tests run against [LiteSVM], an in-process Solana VM. It executes the real
//! compiled `.so` bytecode — the same artifact that gets deployed — but without
//! a validator, RPC, or network. That makes the adversarial suite fast enough
//! to run on every save, and lets us do things a validator will not, such as
//! moving the clock forward to test expiry.
//!
//! LiteSVM 0.10 bundles Token-2022 v10, so the token CPIs under test are real
//! Token-2022 CPIs, not stubs.
//!
//! What LiteSVM does **not** give us is the real runtime's behaviour around
//! native programs and cluster feature gates. Anything touching the ZK ElGamal
//! proof program is therefore tested against a validator instead — see
//! `tests/confidential/`.
//!
//! [LiteSVM]: https://github.com/LiteSVM/litesvm

use anchor_lang::{
    prelude::Pubkey,
    solana_program::{instruction::Instruction, program_pack::Pack, system_instruction},
};
use litesvm::{types::FailedTransactionMetadata, LiteSVM};
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

pub mod dvp;

pub use spl_associated_token_account_interface::address::get_associated_token_address_with_program_id;

/// One SOL in lamports.
pub const SOL: u64 = 1_000_000_000;

/// A deterministic 32-byte cluster domain for tests.
///
/// Real deployments use the cluster genesis hash. Tests need a fixed value so
/// expected `terms_hash` values are stable across runs.
pub const TEST_CLUSTER_DOMAIN: [u8; 32] = *b"veil-dvp-test-cluster-domain-00\0";

/// The Token-2022 program id.
pub fn token_2022_id() -> Pubkey {
    spl_token_2022_interface::id()
}

/// Directory holding the compiled program artifacts.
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

/// A LiteSVM instance with both Veil DvP programs loaded.
pub struct TestEnv {
    pub svm: LiteSVM,
}

impl TestEnv {
    pub fn new() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(veil_settlement::ID, &program_bytes("veil_settlement"))
            .expect("failed to load veil_settlement");
        svm.add_program(eligibility_hook::ID, &program_bytes("eligibility_hook"))
            .expect("failed to load eligibility_hook");
        Self { svm }
    }

    /// Airdrop and return a fresh signer.
    pub fn actor(&mut self, sol: u64) -> Keypair {
        let kp = Keypair::new();
        self.svm
            .airdrop(&kp.pubkey(), sol * SOL)
            .expect("airdrop failed");
        kp
    }

    /// Sign and send a transaction.
    ///
    /// The error is boxed because `FailedTransactionMetadata` carries the full
    /// transaction log and is several hundred bytes.
    pub fn send(
        &mut self,
        ixs: &[Instruction],
        payer: &Keypair,
        extra_signers: &[&Keypair],
    ) -> Result<(), Box<FailedTransactionMetadata>> {
        let blockhash = self.svm.latest_blockhash();
        let msg = Message::new_with_blockhash(ixs, Some(&payer.pubkey()), &blockhash);

        // Deduplicate by pubkey. A caller may legitimately pass the same
        // keypair as both payer and authority (the issuer mints to accounts it
        // also pays for), and Solana rejects a duplicate signer with
        // `TooManySigners`.
        let mut signers: Vec<&Keypair> = vec![payer];
        for candidate in extra_signers {
            if !signers.iter().any(|s| s.pubkey() == candidate.pubkey()) {
                signers.push(candidate);
            }
        }

        let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), &signers)
            .expect("failed to sign transaction");
        self.svm.send_transaction(tx).map(|_| ()).map_err(Box::new)
    }

    // -- Mock asset construction ------------------------------------------
    //
    // Everything created here is a mock for a test cluster. No extensions are
    // enabled at M1; the transfer hook lands in M2 and confidential transfers
    // in M4.

    /// Create a Token-2022 mint with no extensions.
    pub fn create_mint(&mut self, payer: &Keypair, authority: &Pubkey, decimals: u8) -> Pubkey {
        let mint = Keypair::new();
        let space = spl_token_2022_interface::state::Mint::LEN;
        let lamports = self.svm.minimum_balance_for_rent_exemption(space);

        let create = system_instruction::create_account(
            &payer.pubkey(),
            &mint.pubkey(),
            lamports,
            space as u64,
            &token_2022_id(),
        );
        let init = spl_token_2022_interface::instruction::initialize_mint2(
            &token_2022_id(),
            &mint.pubkey(),
            authority,
            None,
            decimals,
        )
        .expect("initialize_mint2");

        self.send(&[create, init], payer, &[&mint])
            .expect("create_mint failed");
        mint.pubkey()
    }

    /// Create the associated token account for `owner` and `mint`.
    pub fn create_ata(&mut self, payer: &Keypair, owner: &Pubkey, mint: &Pubkey) -> Pubkey {
        let ix =
            spl_associated_token_account_interface::instruction::create_associated_token_account(
                &payer.pubkey(),
                owner,
                mint,
                &token_2022_id(),
            );
        self.send(&[ix], payer, &[]).expect("create_ata failed");
        self.ata(owner, mint)
    }

    /// Derive an associated token address for the Token-2022 program.
    pub fn ata(&self, owner: &Pubkey, mint: &Pubkey) -> Pubkey {
        get_associated_token_address_with_program_id(owner, mint, &token_2022_id())
    }

    /// Mint mock units to a token account.
    pub fn mint_to(
        &mut self,
        payer: &Keypair,
        mint: &Pubkey,
        authority: &Keypair,
        destination: &Pubkey,
        amount: u64,
    ) {
        let ix = spl_token_2022_interface::instruction::mint_to(
            &token_2022_id(),
            mint,
            destination,
            &authority.pubkey(),
            &[],
            amount,
        )
        .expect("mint_to");
        self.send(&[ix], payer, &[authority])
            .expect("mint_to failed");
    }

    /// Read a token account balance. Panics if the account does not exist —
    /// a balance assertion against a missing account is always a test bug.
    pub fn balance(&self, token_account: &Pubkey) -> u64 {
        let acct = self
            .svm
            .get_account(token_account)
            .unwrap_or_else(|| panic!("token account {token_account} does not exist"));
        spl_token_2022_interface::state::Account::unpack(
            &acct.data[..spl_token_2022_interface::state::Account::LEN],
        )
        .expect("failed to unpack token account")
        .amount
    }

    /// Balance, or `None` if the account does not exist (e.g. a closed vault).
    pub fn balance_opt(&self, token_account: &Pubkey) -> Option<u64> {
        let acct = self.svm.get_account(token_account)?;
        if acct.data.len() < spl_token_2022_interface::state::Account::LEN {
            return None;
        }
        spl_token_2022_interface::state::Account::unpack(
            &acct.data[..spl_token_2022_interface::state::Account::LEN],
        )
        .ok()
        .map(|a| a.amount)
    }

    /// Move the validator clock forward. Used to test expiry (INV-07).
    pub fn warp_to(&mut self, unix_timestamp: i64) {
        let mut clock = self
            .svm
            .get_sysvar::<anchor_lang::solana_program::clock::Clock>();
        clock.unix_timestamp = unix_timestamp;
        self.svm.set_sysvar(&clock);
    }

    pub fn now(&self) -> i64 {
        self.svm
            .get_sysvar::<anchor_lang::solana_program::clock::Clock>()
            .unix_timestamp
    }
}

impl Default for TestEnv {
    fn default() -> Self {
        Self::new()
    }
}
