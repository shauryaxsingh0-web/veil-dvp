//! Does the workspace's Token-2022 crate encode the confidential-transfer
//! instructions the same way the version already proven against devnet does?
//!
//! Veil has to build five Token-2022 instructions itself:
//!
//! | instruction | built by | why Veil and not a CLI |
//! |---|---|---|
//! | `Reallocate` | `veil-settlement`, PDA-signed | the cash vault is owned by the quote PDA |
//! | `ConfigureAccount` | `veil-settlement`, PDA-signed | same — and it binds the buyer's ElGamal key |
//! | `Deposit` | `veil-settlement`, PDA-signed | same |
//! | `ApplyPendingBalance` | `veil-settlement`, PDA-signed | same |
//! | `Transfer` | `settle_confidential`, on chain | the cash leg itself |
//!
//! All five are built with the workspace family (`spl-token-2022-interface
//! 2.1.0`, `solana-zk-sdk 4.0.0`), which the Anchor 1.1.2 programs are pinned
//! to. The instructions actually accepted by devnet's Token-2022 in
//! `scripts/run-m4-cpi-spike.sh` and `scripts/run-m4-split-authority.sh` were
//! built with `3.0.0` / `7.0.1`.
//!
//! Those two families are not cosmetically different. Between them `PodU64` was
//! replaced by `U64`, `PodBool` by `Bool`, `OptionalNonZeroPubkey` by
//! `MaybeNull<Address>`, and `Pubkey` by `Address`; `ExtensionType` gained a new
//! variant. Each change is *claimed* to preserve the wire layout. If any of them
//! does not, the on-chain path is dead and the failure would surface as an
//! opaque Token-2022 error several layers up.
//!
//! So the bytes are pinned here against golden vectors captured from the 3.0.0
//! build — `cargo run --bin m4-golden-transfer` in `tools/m4-context-probe` —
//! for fixed inputs. The emitter and this file share the same fixture constants
//! verbatim; if you change one, change both and re-capture.

use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::solana_program::pubkey::Pubkey;
use solana_zk_sdk::encryption::pod::{
    auth_encryption::PodAeCiphertext, elgamal::PodElGamalCiphertext,
};
use spl_token_2022_interface::extension::confidential_transfer::instruction as ct;
use spl_token_2022_interface::extension::ExtensionType;
use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;

// --------------------------------------------------------------- fixtures --
//
// Deterministic stand-ins. Nothing secret: these are public byte patterns, and
// they are the same ones `tools/m4-context-probe/src/bin/golden_transfer.rs`
// uses.

const SOURCE: [u8; 32] = [1u8; 32];
const MINT: [u8; 32] = [2u8; 32];
const DEST: [u8; 32] = [3u8; 32];
const AUTHORITY: [u8; 32] = [4u8; 32];
const EQ_CTX: [u8; 32] = [5u8; 32];
const VAL_CTX: [u8; 32] = [6u8; 32];
const RANGE_CTX: [u8; 32] = [7u8; 32];
const PAYER: [u8; 32] = [8u8; 32];
const PUBKEY_VALIDITY_CTX: [u8; 32] = [9u8; 32];

const DECRYPTABLE_ZERO: [u8; 36] = [0xD0u8; 36];
const NEW_DECRYPTABLE: [u8; 36] = [0xE4u8; 36];
const TRANSFER_DECRYPTABLE: [u8; 36] = [0xA1u8; 36];
const AUDITOR_LO: [u8; 64] = [0xB2u8; 64];
const AUDITOR_HI: [u8; 64] = [0xC3u8; 64];

const MAX_PENDING_CREDIT_COUNTER: u64 = 65_536;
const DEPOSIT_AMOUNT: u64 = 300_000_000;
const DEPOSIT_DECIMALS: u8 = 6;
const EXPECTED_PENDING_CREDIT_COUNTER: u64 = 1;

fn key(bytes: [u8; 32]) -> Pubkey {
    Pubkey::new_from_array(bytes)
}

// --------------------------------------------------------------- builders --

fn build_reallocate() -> Instruction {
    spl_token_2022_interface::instruction::reallocate(
        &spl_token_2022_interface::id(),
        &key(SOURCE),
        &key(PAYER),
        &key(AUTHORITY),
        &[],
        &[ExtensionType::ConfidentialTransferAccount],
    )
    .expect("build reallocate")
}

fn build_configure_account() -> Instruction {
    let decryptable: PodAeCiphertext = bytemuck::cast(DECRYPTABLE_ZERO);
    ct::inner_configure_account(
        &spl_token_2022_interface::id(),
        &key(SOURCE),
        &key(MINT),
        &decryptable,
        MAX_PENDING_CREDIT_COUNTER,
        &key(AUTHORITY),
        &[],
        ProofLocation::ContextStateAccount(&key(PUBKEY_VALIDITY_CTX)),
    )
    .expect("build inner_configure_account")
}

fn build_deposit() -> Instruction {
    ct::deposit(
        &spl_token_2022_interface::id(),
        &key(SOURCE),
        &key(MINT),
        DEPOSIT_AMOUNT,
        DEPOSIT_DECIMALS,
        &key(AUTHORITY),
        &[],
    )
    .expect("build deposit")
}

fn build_apply_pending_balance() -> Instruction {
    let decryptable: PodAeCiphertext = bytemuck::cast(NEW_DECRYPTABLE);
    ct::inner_apply_pending_balance(
        &spl_token_2022_interface::id(),
        &key(SOURCE),
        EXPECTED_PENDING_CREDIT_COUNTER,
        &decryptable,
        &key(AUTHORITY),
        &[],
    )
    .expect("build inner_apply_pending_balance")
}

fn build_transfer() -> Instruction {
    // The pod types keep their inner array private in this family, so they are
    // built by `bytemuck` cast — the same reinterpretation the on-chain program
    // does when it reads these fields out of instruction data.
    let decryptable: PodAeCiphertext = bytemuck::cast(TRANSFER_DECRYPTABLE);
    let ct_lo: PodElGamalCiphertext = bytemuck::cast(AUDITOR_LO);
    let ct_hi: PodElGamalCiphertext = bytemuck::cast(AUDITOR_HI);
    ct::inner_transfer(
        &spl_token_2022_interface::id(),
        &key(SOURCE),
        &key(MINT),
        &key(DEST),
        &decryptable,
        &ct_lo,
        &ct_hi,
        &key(AUTHORITY),
        &[],
        ProofLocation::ContextStateAccount(&key(EQ_CTX)),
        ProofLocation::ContextStateAccount(&key(VAL_CTX)),
        ProofLocation::ContextStateAccount(&key(RANGE_CTX)),
    )
    .expect("build inner_transfer")
}

// ---------------------------------------------------------------- goldens --
//
// Captured from `cargo run --bin m4-golden-transfer` in
// `tools/m4-context-probe`, which builds the same five instructions with
// `spl-token-2022-interface 3.0.0` / `solana-zk-sdk 7.0.1` — the family whose
// output devnet's Token-2022 actually accepted.

/// One golden vector: the account list and the instruction data, exactly.
struct Golden {
    /// `(pubkey, is_writable, is_signer)` in order. Checking the *identity* and
    /// not merely the flags is what catches a reordering that happens to
    /// preserve writability.
    accounts: &'static [([u8; 32], bool, bool)],
    data: &'static str,
}

/// `TokenInstruction::Reallocate` (0x1d) then the extension types as LE `u16`.
/// `ConfidentialTransferAccount` is discriminant 5 in both families — 3.0.0
/// added `PermissionedBurn`, but after this variant, so the value is unchanged.
/// That is the sort of thing this vector exists to notice.
const GOLDEN_REALLOCATE: Golden = Golden {
    accounts: &[
        (SOURCE, true, false),
        (PAYER, true, true),
        ([0u8; 32], false, false), // the system program
        (AUTHORITY, false, true),
    ],
    data: "1d0500",
};

/// `ConfidentialTransferExtension` (0x1b) ‖ `ConfigureAccount` (0x02) ‖
/// 36-byte decryptable zero balance ‖ LE `u64` counter ‖ `i8` proof offset.
const GOLDEN_CONFIGURE_ACCOUNT: Golden = Golden {
    accounts: &[
        (SOURCE, true, false),
        (MINT, false, false),
        (PUBKEY_VALIDITY_CTX, false, false),
        (AUTHORITY, false, true),
    ],
    data: "1b02\
           d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0\
           0000010000000000\
           00",
};

/// `0x1b` ‖ `Deposit` (0x05) ‖ LE `u64` amount ‖ `u8` decimals.
const GOLDEN_DEPOSIT: Golden = Golden {
    accounts: &[
        (SOURCE, true, false),
        (MINT, false, false),
        (AUTHORITY, false, true),
    ],
    data: "1b05\
           00a3e11100000000\
           06",
};

/// `0x1b` ‖ `ApplyPendingBalance` (0x08) ‖ LE `u64` expected counter ‖ 36-byte
/// new decryptable available balance.
const GOLDEN_APPLY_PENDING_BALANCE: Golden = Golden {
    accounts: &[(SOURCE, true, false), (AUTHORITY, false, true)],
    data: "1b08\
           0100000000000000\
           e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4e4",
};

/// `0x1b` ‖ `Transfer` (0x07) ‖ 36-byte decryptable ‖ two 64-byte auditor
/// ciphertexts ‖ three `i8` proof offsets, all zero because every proof lives in
/// a context state account rather than at an instruction offset.
const GOLDEN_TRANSFER: Golden = Golden {
    accounts: &[
        (SOURCE, true, false),
        (MINT, false, false),
        (DEST, true, false),
        (EQ_CTX, false, false),
        (VAL_CTX, false, false),
        (RANGE_CTX, false, false),
        (AUTHORITY, false, true), // the ONLY signer
    ],
    data: "1b07\
           a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1\
           b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2\
           b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2\
           c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3\
           c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3\
           000000",
};

/// Assert an instruction matches its golden vector byte for byte.
fn assert_matches(label: &str, ix: &Instruction, golden: &Golden) {
    assert_eq!(
        ix.program_id,
        spl_token_2022_interface::id(),
        "{label}: program id"
    );
    assert_eq!(
        ix.accounts.len(),
        golden.accounts.len(),
        "{label}: account count"
    );
    for (i, (pubkey, writable, signer)) in golden.accounts.iter().enumerate() {
        assert_eq!(
            ix.accounts[i].pubkey,
            key(*pubkey),
            "{label}: account {i} identity"
        );
        assert_eq!(
            ix.accounts[i].is_writable, *writable,
            "{label}: account {i} writability"
        );
        assert_eq!(
            ix.accounts[i].is_signer, *signer,
            "{label}: account {i} signer flag"
        );
    }
    let expected: String = golden.data.chars().filter(|c| !c.is_whitespace()).collect();
    let actual: String = ix.data.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        actual.len() / 2,
        expected.len() / 2,
        "{label}: instruction data length"
    );
    assert_eq!(actual, expected, "{label}: instruction data bytes");
}

// ------------------------------------------------------------------ tests --

#[test]
fn encodes_the_same_bytes_as_the_version_proven_against_devnet() {
    let ix = build_transfer();
    assert_matches("transfer", &ix, &GOLDEN_TRANSFER);
    assert_eq!(ix.data.len(), 169, "transfer: instruction data length");

    // Spot-check the two discriminator bytes so a failure above is readable:
    // TokenInstruction::ConfidentialTransferExtension (0x1b) then
    // ConfidentialTransferInstruction::Transfer (0x07).
    assert_eq!(&ix.data[..2], &[0x1b, 0x07]);
    assert_eq!(&ix.data[166..], &[0, 0, 0]);
}

/// The authority is the only signer, and no proof context is writable. This is
/// what lets a program-signed PDA authorise the transfer without any account
/// being mutated behind the caller's back.
#[test]
fn only_the_authority_signs_and_no_context_is_writable() {
    let ix = build_transfer();
    let signers: Vec<_> = ix.accounts.iter().filter(|m| m.is_signer).collect();
    assert_eq!(signers.len(), 1, "exactly one signer");
    assert_eq!(signers[0].pubkey, key(AUTHORITY));
    for i in 3..6 {
        assert!(!ix.accounts[i].is_writable, "proof context {i} is writable");
        assert!(!ix.accounts[i].is_signer, "proof context {i} signs");
    }
}

/// `Reallocate` is the step that is easy to miss: a token account created at
/// base size returns `InvalidAccountData` from `ConfigureAccount` until it has
/// run. Veil must emit it as a PDA-signed CPI, so its encoding matters as much
/// as the transfer's.
#[test]
fn reallocate_encodes_identically() {
    let ix = build_reallocate();
    // The system program is account 2 and is the all-zero address, which is why
    // the golden vector can name it as a literal.
    assert_eq!(ix.accounts[2].pubkey, solana_sdk_ids::system_program::ID);
    assert_matches("reallocate", &ix, &GOLDEN_REALLOCATE);
}

/// `ConfigureAccount` carries the 36-byte decryptable zero balance and the
/// pending-credit counter as a LE `u64` — the field whose type changed from
/// `PodU64` to `U64` between the two families.
#[test]
fn configure_account_encodes_identically() {
    let ix = build_configure_account();
    assert_matches("configure_account", &ix, &GOLDEN_CONFIGURE_ACCOUNT);
    assert_eq!(&ix.data[..2], &[0x1b, 0x02]);
    // The counter, decoded back out of the wire bytes rather than trusted.
    let counter = u64::from_le_bytes(ix.data[38..46].try_into().expect("counter slice"));
    assert_eq!(counter, MAX_PENDING_CREDIT_COUNTER);
    // Proof offset 0: the proof lives in a context state account.
    assert_eq!(ix.data[46], 0);
}

/// `Deposit` moves the vault's public balance into its pending confidential
/// balance. The amount is public here **by design** — see
/// `docs/PRIVACY_MODEL.md` §5: deposits leak, transfers do not.
#[test]
fn deposit_encodes_identically() {
    let ix = build_deposit();
    assert_matches("deposit", &ix, &GOLDEN_DEPOSIT);
    assert_eq!(&ix.data[..2], &[0x1b, 0x05]);
    let amount = u64::from_le_bytes(ix.data[2..10].try_into().expect("amount slice"));
    assert_eq!(amount, DEPOSIT_AMOUNT);
    assert_eq!(ix.data[10], DEPOSIT_DECIMALS);
}

/// `ApplyPendingBalance` moves pending to available. Its expected-counter field
/// is what makes it fail loudly if a deposit landed that the caller did not
/// account for, so the encoding of that counter is load-bearing.
#[test]
fn apply_pending_balance_encodes_identically() {
    let ix = build_apply_pending_balance();
    assert_matches("apply_pending_balance", &ix, &GOLDEN_APPLY_PENDING_BALANCE);
    assert_eq!(&ix.data[..2], &[0x1b, 0x08]);
    let counter = u64::from_le_bytes(ix.data[2..10].try_into().expect("counter slice"));
    assert_eq!(counter, EXPECTED_PENDING_CREDIT_COUNTER);
    assert_eq!(&ix.data[10..], &NEW_DECRYPTABLE);
}

/// Every one of the five, in one place, so a reviewer can see the whole set the
/// on-chain path depends on rather than five separate claims.
#[test]
fn every_instruction_veil_builds_itself_is_pinned() {
    let cases: [(&str, Instruction, &Golden); 5] = [
        ("reallocate", build_reallocate(), &GOLDEN_REALLOCATE),
        (
            "configure_account",
            build_configure_account(),
            &GOLDEN_CONFIGURE_ACCOUNT,
        ),
        ("deposit", build_deposit(), &GOLDEN_DEPOSIT),
        (
            "apply_pending_balance",
            build_apply_pending_balance(),
            &GOLDEN_APPLY_PENDING_BALANCE,
        ),
        ("transfer", build_transfer(), &GOLDEN_TRANSFER),
    ];
    for (label, ix, golden) in &cases {
        assert_matches(label, ix, golden);
    }
}
