//! Emit golden encoding vectors for every Token-2022 instruction Veil has to
//! build itself — `Reallocate`, `ConfigureAccount`, `Deposit`,
//! `ApplyPendingBalance` and the confidential `Transfer` — using the dependency
//! family that was **actually accepted by devnet's Token-2022**
//! (`spl-token-2022-interface 3.0.0`, `solana-zk-sdk 7.0.1`) in
//! `scripts/run-m4-cpi-spike.sh` and `scripts/run-m4-split-authority.sh`.
//!
//! Veil must build these with the Anchor 1.1.2 family (`2.1.0` / `4.0.0`) —
//! `Transfer` on chain inside `settle_confidential`, the other four from the
//! workspace harness that drives a real settlement. If the two encoders disagree
//! by one byte, that path is dead, and the failure would surface as an opaque
//! Token-2022 error several layers up. So the bytes are pinned:
//! `tests/confidential/encoding_parity.rs` asserts its own output equals
//! whatever this prints.
//!
//! The two families are not cosmetically different. Between them
//! `PodU64`→`U64`, `PodBool`→`Bool`, `OptionalNonZeroPubkey`→`MaybeNull<Address>`
//! and `Pubkey`→`Address` were all swapped. Each is *claimed* to be
//! layout-identical; this is the measurement that decides it.
//!
//! Inputs are fixed, public byte patterns. Nothing secret is involved: this
//! builds instructions, it does not touch a key or a balance.

use solana_address::Address;
use solana_instruction::Instruction;
use solana_zk_sdk_pod::encryption::{
    auth_encryption::PodAeCiphertext, elgamal::PodElGamalCiphertext,
};
use spl_token_2022_interface::extension::confidential_transfer::instruction as ct;
use spl_token_2022_interface::extension::ExtensionType;
use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;

/// Deterministic stand-ins, shared with the workspace test verbatim.
const SOURCE: [u8; 32] = [1u8; 32];
const MINT: [u8; 32] = [2u8; 32];
const DEST: [u8; 32] = [3u8; 32];
const AUTHORITY: [u8; 32] = [4u8; 32];
const EQ_CTX: [u8; 32] = [5u8; 32];
const VAL_CTX: [u8; 32] = [6u8; 32];
const RANGE_CTX: [u8; 32] = [7u8; 32];
const PAYER: [u8; 32] = [8u8; 32];
const PUBKEY_VALIDITY_CTX: [u8; 32] = [9u8; 32];

/// Fixed ciphertext byte patterns. These are not valid ciphertexts and do not
/// need to be: encoding does not interpret them, and using recognisable
/// constants makes a byte-level diff readable.
const DECRYPTABLE_ZERO: [u8; 36] = [0xD0u8; 36];
const NEW_DECRYPTABLE: [u8; 36] = [0xE4u8; 36];
const TRANSFER_DECRYPTABLE: [u8; 36] = [0xA1u8; 36];
const AUDITOR_LO: [u8; 64] = [0xB2u8; 64];
const AUDITOR_HI: [u8; 64] = [0xC3u8; 64];

const MAX_PENDING_CREDIT_COUNTER: u64 = 65_536;
const DEPOSIT_AMOUNT: u64 = 300_000_000;
const DEPOSIT_DECIMALS: u8 = 6;
const EXPECTED_PENDING_CREDIT_COUNTER: u64 = 1;

fn addr(bytes: [u8; 32]) -> Address {
    Address::new_from_array(bytes)
}

/// Print one instruction in the exact shape the workspace test pins.
fn emit(label: &str, ix: &Instruction) {
    println!("---- {label} ----");
    println!("program_id = {}", ix.program_id);
    println!("accounts   = {}", ix.accounts.len());
    for (i, m) in ix.accounts.iter().enumerate() {
        println!("  [{i}] {} w={} s={}", m.pubkey, m.is_writable, m.is_signer);
    }
    println!("data_len   = {}", ix.data.len());
    println!(
        "data       = {}",
        ix.data
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    println!();
}

fn main() {
    let token_program = spl_token_2022_interface::id();

    // -- Reallocate: adds room for the confidential-transfer extension. ------
    //
    // A token account created at base size returns `InvalidAccountData` from
    // `ConfigureAccount` until this has run — the CLI does it silently as its
    // first transaction, which is why it is easy to miss and worth pinning.
    let reallocate = spl_token_2022_interface::instruction::reallocate(
        &token_program,
        &addr(SOURCE),
        &addr(PAYER),
        &addr(AUTHORITY),
        &[],
        &[ExtensionType::ConfidentialTransferAccount],
    )
    .expect("build reallocate");
    emit("reallocate", &reallocate);

    // -- ConfigureAccount: binds an ElGamal key to the account. --------------
    let configure = ct::inner_configure_account(
        &token_program,
        &addr(SOURCE),
        &addr(MINT),
        &PodAeCiphertext(DECRYPTABLE_ZERO),
        MAX_PENDING_CREDIT_COUNTER,
        &addr(AUTHORITY),
        &[],
        ProofLocation::ContextStateAccount(&addr(PUBKEY_VALIDITY_CTX)),
    )
    .expect("build inner_configure_account");
    emit("configure_account", &configure);

    // -- Deposit: public balance -> pending confidential balance. ------------
    let deposit = ct::deposit(
        &token_program,
        &addr(SOURCE),
        &addr(MINT),
        DEPOSIT_AMOUNT,
        DEPOSIT_DECIMALS,
        &addr(AUTHORITY),
        &[],
    )
    .expect("build deposit");
    emit("deposit", &deposit);

    // -- ApplyPendingBalance: pending -> available. --------------------------
    let apply = ct::inner_apply_pending_balance(
        &token_program,
        &addr(SOURCE),
        EXPECTED_PENDING_CREDIT_COUNTER,
        &PodAeCiphertext(NEW_DECRYPTABLE),
        &addr(AUTHORITY),
        &[],
    )
    .expect("build inner_apply_pending_balance");
    emit("apply_pending_balance", &apply);

    // -- Transfer: the one `settle_confidential` builds on chain. ------------
    let transfer = ct::inner_transfer(
        &token_program,
        &addr(SOURCE),
        &addr(MINT),
        &addr(DEST),
        &PodAeCiphertext(TRANSFER_DECRYPTABLE),
        &PodElGamalCiphertext(AUDITOR_LO),
        &PodElGamalCiphertext(AUDITOR_HI),
        &addr(AUTHORITY),
        &[],
        ProofLocation::ContextStateAccount(&addr(EQ_CTX)),
        ProofLocation::ContextStateAccount(&addr(VAL_CTX)),
        ProofLocation::ContextStateAccount(&addr(RANGE_CTX)),
    )
    .expect("build inner_transfer");
    emit("transfer", &transfer);
}
