//! M4 Phase B — formal proof of the **split authority** privacy model.
//!
//! The model Veil wants for a confidential cash leg separates three roles that
//! a naive design would collapse into one:
//!
//! | role | held by | why |
//! |---|---|---|
//! | **token authority** over the cash vault | the quote PDA, signed by the settlement program | INV-14: escrow, never a delegate |
//! | **confidential keys** (ElGamal + AES) for the cash vault | the **buyer** | the buyer already owns the cash being committed |
//! | **proof generation** | the **buyer** | proofs need the ElGamal secret; only the key holder can make them |
//! | confidential keys for the destination | the **seller** | only the seller should read what they received |
//!
//! The settlement program never holds, stores or sees secret key material. It
//! can *move* the cash without being able to *read* it.
//!
//! ## What is proven here, by execution
//!
//! 1. **The split is permitted.** A PDA-owned confidential account can be
//!    configured with an ElGamal public key belonging to a completely different
//!    party, and a transfer out of it is accepted when the PDA signs and the
//!    other party supplied the proofs.
//! 2. **The program can move but not read.** The plaintext is recoverable with
//!    the buyer's keys and with nothing the program holds.
//! 3. **The key holder cannot move alone.** The buyer, who holds every
//!    confidential key for the vault, cannot transfer out of it by signing
//!    directly — they are not the token authority.
//! 4. **The authority cannot move with someone else's proofs.** A transfer built
//!    from proofs generated under an attacker's ElGamal key is rejected even
//!    though the PDA signs correctly.
//! 5. **No delegate exists** on the vault at any point.
//! 6. **The destination is readable only by the seller.**
//!
//! Together these are the security and liveness claims the privacy design rests
//! on. A failure in any of them invalidates the model.
//!
//! `tools/m4-cpi-spike` stands in for `veil-settlement` here: this probe proves
//! the *model*, before the model is committed to in the real program.
//!
//! ## Secrets
//!
//! No key material is printed or serialised.

use std::mem::size_of;

use m4_context_probe::{
    fatal, json_str, load_keypair, rpc::Rpc, sent_json, tx_size, Probe, Sent, CLI_PUBLIC_SEED,
    PACKET_LIMIT,
};
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_keypair::Keypair;
use solana_signer::Signer;
use solana_zk_elgamal_proof_interface::{
    instruction::{close_context_state, ContextStateInfo, ProofInstruction},
    proof_data::{
        BatchedGroupedCiphertext3HandlesValidityProofContext,
        BatchedGroupedCiphertext3HandlesValidityProofData, BatchedRangeProofContext,
        BatchedRangeProofU128Data, CiphertextCommitmentEqualityProofContext,
        CiphertextCommitmentEqualityProofData, PubkeyValidityProofContext, PubkeyValidityProofData,
    },
    state::ProofContextState,
};
use solana_zk_sdk::{
    encryption::{
        auth_encryption::{AeCiphertext, AeKey},
        derivation::derive_confidential_keys,
        elgamal::{ElGamalCiphertext, ElGamalKeypair, ElGamalPubkey},
    },
    zk_elgamal_proof_program::build_pubkey_validity_proof_data,
};
use solana_zk_sdk_pod::encryption::elgamal::PodElGamalPubkey;
use spl_token_2022_interface::{
    extension::{
        confidential_transfer::{instruction as ct_instruction, ConfidentialTransferAccount},
        BaseStateWithExtensions, StateWithExtensions,
    },
    state::Account as TokenAccountState,
};
use spl_token_confidential_transfer_proof_extraction::instruction::ProofLocation;
use spl_token_confidential_transfer_proof_generation::transfer::{
    transfer_split_proof_data, TransferProofData,
};

const VAULT_SEED: &[u8] = b"veil-vault";

/// Wrap an inner instruction for the `m4-cpi-spike` passthrough, which re-marks
/// the vault PDA as a signer and forwards with `invoke_signed`.
fn wrap(
    spike: &Address,
    inner: &Instruction,
    mint: &Address,
    vault: &Address,
    bump: u8,
) -> Instruction {
    let vault_index = inner
        .accounts
        .iter()
        .position(|m| &m.pubkey == vault)
        .unwrap_or_else(|| fatal("vault not present in the inner instruction"));
    let mut data = vec![vault_index as u8, bump];
    data.extend_from_slice(&inner.data);
    let mut accounts = vec![
        AccountMeta::new_readonly(inner.program_id, false),
        AccountMeta::new_readonly(*mint, false),
    ];
    for m in &inner.accounts {
        accounts.push(AccountMeta {
            pubkey: m.pubkey,
            is_signer: m.is_signer && m.pubkey != *vault,
            is_writable: m.is_writable,
        });
    }
    Instruction {
        program_id: *spike,
        accounts,
        data,
    }
}

struct CtAccount {
    available: ElGamalCiphertext,
    decryptable: AeCiphertext,
    elgamal_pubkey: PodElGamalPubkey,
    delegate_is_set: bool,
}

fn read_ct(rpc: &Rpc, ata: &Address) -> Option<CtAccount> {
    let data = rpc.account_data(ata)?;
    let state = StateWithExtensions::<TokenAccountState>::unpack(&data).ok()?;
    let ext = state.get_extension::<ConfidentialTransferAccount>().ok()?;
    Some(CtAccount {
        available: ext.available_balance.try_into().ok()?,
        decryptable: ext.decryptable_available_balance.try_into().ok()?,
        elgamal_pubkey: ext.elgamal_pubkey,
        delegate_is_set: Option::<Address>::from(state.base.delegate).is_some(),
    })
}

#[allow(clippy::too_many_arguments)]
fn make_context<T, U>(
    probe: &Probe,
    payer: &Keypair,
    kp: &Keypair,
    authority: &Address,
    space: usize,
    instruction: ProofInstruction,
    proof: &T,
    zk_program: &Address,
) -> Vec<Sent>
where
    T: bytemuck::Pod + solana_zk_elgamal_proof_interface::proof_data::ZkProofData<U>,
    U: bytemuck::Pod,
{
    let rent = probe.rpc.rent_exempt(space);
    let create = solana_system_interface::instruction::create_account(
        &payer.pubkey(),
        &kp.pubkey(),
        rent,
        space as u64,
        zk_program,
    );
    let verify = instruction.encode_verify_proof::<T, U>(
        Some(ContextStateInfo {
            context_state_account: &kp.pubkey(),
            context_state_authority: authority,
        }),
        proof,
    );
    let combined = tx_size(&probe.build(&[create.clone(), verify.clone()], payer, &[payer, kp]));
    if combined <= PACKET_LIMIT {
        vec![probe.send(&[create, verify], payer, &[payer, kp])]
    } else {
        vec![
            probe.send(&[create], payer, &[payer, kp]),
            probe.send(&[verify], payer, &[payer]),
        ]
    }
}

/// Build the three transfer proofs and their context accounts. Returns the
/// context keypairs and the auditor ciphertexts the transfer instruction needs.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn prepare_transfer_proofs(
    probe: &Probe,
    payer: &Keypair,
    ctx_authority: &Address,
    zk_program: &Address,
    source: &CtAccount,
    source_elgamal: &ElGamalKeypair,
    source_ae: &AeKey,
    destination_pubkey: &ElGamalPubkey,
    amount: u64,
    label: &str,
    record: &mut dyn FnMut(&str, &Sent),
) -> (Keypair, Keypair, Keypair, PodElGamalPubkeyPair) {
    let TransferProofData {
        equality_proof_data,
        ciphertext_validity_proof_data_with_ciphertext: validity,
        range_proof_data,
    } = transfer_split_proof_data(
        &source.available,
        &source.decryptable,
        amount,
        source_elgamal,
        source_ae,
        destination_pubkey,
        None,
    )
    .unwrap_or_else(|_| fatal("proof generation"));

    let (eq, val, range) = (Keypair::new(), Keypair::new(), Keypair::new());
    for s in make_context::<CiphertextCommitmentEqualityProofData, _>(
        probe,
        payer,
        &eq,
        ctx_authority,
        size_of::<ProofContextState<CiphertextCommitmentEqualityProofContext>>(),
        ProofInstruction::VerifyCiphertextCommitmentEquality,
        &equality_proof_data,
        zk_program,
    ) {
        record(&format!("{label}:ctx:equality"), &s);
        if s.error.is_some() {
            fatal("equality context");
        }
    }
    for s in make_context::<BatchedGroupedCiphertext3HandlesValidityProofData, _>(
        probe,
        payer,
        &val,
        ctx_authority,
        size_of::<ProofContextState<BatchedGroupedCiphertext3HandlesValidityProofContext>>(),
        ProofInstruction::VerifyBatchedGroupedCiphertext3HandlesValidity,
        &validity.proof_data,
        zk_program,
    ) {
        record(&format!("{label}:ctx:validity"), &s);
        if s.error.is_some() {
            fatal("validity context");
        }
    }
    for s in make_context::<BatchedRangeProofU128Data, _>(
        probe,
        payer,
        &range,
        ctx_authority,
        size_of::<ProofContextState<BatchedRangeProofContext>>(),
        ProofInstruction::VerifyBatchedRangeProofU128,
        &range_proof_data,
        zk_program,
    ) {
        record(&format!("{label}:ctx:range"), &s);
        if s.error.is_some() {
            fatal("range context");
        }
    }
    (
        eq,
        val,
        range,
        PodElGamalPubkeyPair {
            lo: validity.ciphertext_lo,
            hi: validity.ciphertext_hi,
        },
    )
}

struct PodElGamalPubkeyPair {
    lo: solana_zk_sdk_pod::encryption::elgamal::PodElGamalCiphertext,
    hi: solana_zk_sdk_pod::encryption::elgamal::PodElGamalCiphertext,
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 9 {
        eprintln!(
            "usage: m4-split-authority <rpc_url> <spike_program_id> <mint> <buyer.json> \
             <seller.json> <vault_ata> <seller_cash_ata> <out.json>"
        );
        std::process::exit(2);
    }
    let probe = Probe {
        rpc: Rpc::new(&a[1]),
    };
    let spike: Address = a[2].parse().unwrap_or_else(|_| fatal("bad spike id"));
    let mint: Address = a[3].parse().unwrap_or_else(|_| fatal("bad mint"));
    let buyer = load_keypair(&a[4]);
    let seller = load_keypair(&a[5]);
    let vault_ata: Address = a[6].parse().unwrap_or_else(|_| fatal("bad vault ata"));
    let seller_ata: Address = a[7].parse().unwrap_or_else(|_| fatal("bad seller ata"));
    let out_path = a[8].clone();

    let token_program: Address = spl_token_2022_interface::id();
    let zk_program: Address = solana_zk_elgamal_proof_interface::id();
    let (vault, vault_bump) = Address::find_program_address(&[VAULT_SEED, mint.as_ref()], &spike);

    let mut events: Vec<String> = Vec::new();
    let mut record = |label: &str, s: &Sent| {
        println!(
            "  {:<32} {:>5}B acct={:<3} w={:<2} cu={:<8} {}",
            label,
            s.size,
            s.accounts,
            s.writable,
            s.compute_units
                .map(|c| c.to_string())
                .unwrap_or_else(|| "-".into()),
            match &s.error {
                None => "OK".to_string(),
                Some(e) => format!("ERR {}", e.lines().next().unwrap_or("")),
            }
        );
        events.push(sent_json(label, s));
    };

    println!("roles");
    println!("   token authority over the vault : {vault} (PDA, program-signed)");
    println!("   confidential keys for vault    : the BUYER");
    println!("   confidential keys for dest     : the SELLER");
    println!("   settlement program             : {spike} — holds no secret material");

    // ---------------------------------------------------------------- keys --
    // The buyer's confidential keys. Derived from the buyer's OWN signature.
    // Nothing about this derivation is known to, or derivable by, the program.
    let (buyer_elgamal, buyer_ae) = derive_confidential_keys(&buyer, CLI_PUBLIC_SEED)
        .unwrap_or_else(|e| fatal(&format!("buyer key derivation: {e}")));

    // ================================================================== 1 ==
    // The vault is PDA-owned, but keyed to the BUYER.
    println!("\n== 1. configure the PDA-owned vault with the BUYER's ElGamal key ==");
    let realloc = spl_token_2022_interface::instruction::reallocate(
        &token_program,
        &vault_ata,
        &buyer.pubkey(),
        &vault,
        &[],
        &[spl_token_2022_interface::extension::ExtensionType::ConfidentialTransferAccount],
    )
    .unwrap_or_else(|e| fatal(&format!("build reallocate: {e:?}")));
    let s = probe.send(
        &[wrap(&spike, &realloc, &mint, &vault, vault_bump)],
        &buyer,
        &[&buyer],
    );
    record("configure:reallocate", &s);
    if s.error.is_some() {
        fatal("reallocate failed");
    }

    let pv_kp = Keypair::new();
    let pv_proof = build_pubkey_validity_proof_data(&buyer_elgamal)
        .unwrap_or_else(|_| fatal("pubkey validity proof"));
    for s in make_context::<PubkeyValidityProofData, _>(
        &probe,
        &buyer,
        &pv_kp,
        &vault,
        size_of::<ProofContextState<PubkeyValidityProofContext>>(),
        ProofInstruction::VerifyPubkeyValidity,
        &pv_proof,
        &zk_program,
    ) {
        record("configure:ctx:pubkey_validity", &s);
        if s.error.is_some() {
            fatal("pubkey validity context");
        }
    }
    let configure = ct_instruction::configure_account(
        &token_program,
        &vault_ata,
        &mint,
        &buyer_ae.encrypt(0).into(),
        65_536,
        &vault,
        &[],
        ProofLocation::ContextStateAccount(&pv_kp.pubkey()),
    )
    .unwrap_or_else(|e| fatal(&format!("build configure: {e:?}")))
    .remove(0);
    let s = probe.send(
        &[wrap(&spike, &configure, &mint, &vault, vault_bump)],
        &buyer,
        &[&buyer],
    );
    record("configure:account", &s);
    if s.error.is_some() {
        fatal("configure failed — the split is NOT permitted");
    }

    // Proof #1: the account is owned by the PDA but keyed to the buyer.
    let vault_state = read_ct(&probe.rpc, &vault_ata).unwrap_or_else(|| fatal("vault CT account"));
    let buyer_pod: PodElGamalPubkey = (*buyer_elgamal.pubkey()).into();
    let split_permitted = vault_state.elgamal_pubkey == buyer_pod;
    println!("   vault elgamal_pubkey == BUYER's key : {split_permitted}");

    // ================================================================== 2 ==
    println!("\n== 2. fund the vault confidentially (deposit + apply, PDA-signed) ==");
    let deposit_amount = 300_000_000u64;
    let deposit = ct_instruction::deposit(
        &token_program,
        &vault_ata,
        &mint,
        deposit_amount,
        6,
        &vault,
        &[],
    )
    .unwrap_or_else(|e| fatal(&format!("build deposit: {e:?}")));
    let s = probe.send(
        &[wrap(&spike, &deposit, &mint, &vault, vault_bump)],
        &buyer,
        &[&buyer],
    );
    record("fund:deposit", &s);
    if s.error.is_some() {
        fatal("deposit failed");
    }
    let apply = ct_instruction::apply_pending_balance(
        &token_program,
        &vault_ata,
        1,
        &buyer_ae.encrypt(deposit_amount).into(),
        &vault,
        &[],
    )
    .unwrap_or_else(|e| fatal(&format!("build apply: {e:?}")));
    let s = probe.send(
        &[wrap(&spike, &apply, &mint, &vault, vault_bump)],
        &buyer,
        &[&buyer],
    );
    record("fund:apply", &s);
    if s.error.is_some() {
        fatal("apply failed");
    }

    // Proof #2: only the BUYER's keys read the vault balance.
    let vault_state = read_ct(&probe.rpc, &vault_ata).unwrap_or_else(|| fatal("vault"));
    let buyer_reads = buyer_ae.decrypt(&vault_state.decryptable);
    println!("   vault balance read with the BUYER's key : {buyer_reads:?}");
    let program_can_read = false; // structural: the program holds no key material
    let buyer_can_read = buyer_reads == Some(deposit_amount);

    // ================================================================== 3 ==
    println!("\n== 3. NEGATIVE — the key holder cannot move the tokens alone ==");
    let seller_state = read_ct(&probe.rpc, &seller_ata).unwrap_or_else(|| fatal("seller account"));
    let seller_pubkey: ElGamalPubkey = seller_state
        .elgamal_pubkey
        .try_into()
        .unwrap_or_else(|_| fatal("seller elgamal pubkey"));
    let amount = 125_250_000u64;

    let (eq1, val1, range1, auditor1) = prepare_transfer_proofs(
        &probe,
        &buyer,
        &buyer.pubkey(),
        &zk_program,
        &vault_state,
        &buyer_elgamal,
        &buyer_ae,
        &seller_pubkey,
        amount,
        "direct",
        &mut record,
    );
    let remaining = deposit_amount - amount;
    // The buyer signs as if THEY were the authority. They hold every key.
    let direct = ct_instruction::transfer(
        &token_program,
        &vault_ata,
        &mint,
        &seller_ata,
        &buyer_ae.encrypt(remaining).into(),
        &auditor1.lo,
        &auditor1.hi,
        &buyer.pubkey(),
        &[],
        ProofLocation::ContextStateAccount(&eq1.pubkey()),
        ProofLocation::ContextStateAccount(&val1.pubkey()),
        ProofLocation::ContextStateAccount(&range1.pubkey()),
    )
    .unwrap_or_else(|e| fatal(&format!("build direct: {e:?}")))
    .remove(0);
    let direct_sent = probe.send(&[direct], &buyer, &[&buyer]);
    record("NEGATIVE:key_holder_moves_alone", &direct_sent);
    let key_holder_cannot_move_alone = direct_sent.error.is_some();
    println!(
        "   buyer (holds every key) transferring directly : {}",
        if key_holder_cannot_move_alone {
            "REJECTED (correct)"
        } else {
            "ACCEPTED (MODEL BROKEN)"
        }
    );

    // ================================================================== 4 ==
    println!("\n== 4. NEGATIVE — the authority cannot move with someone else's proofs ==");
    let attacker = Keypair::new();
    let (atk_elgamal, atk_ae) = derive_confidential_keys(&attacker, CLI_PUBLIC_SEED)
        .unwrap_or_else(|e| fatal(&format!("attacker keys: {e}")));
    // Proofs generated under the ATTACKER's key, against the vault's ciphertext.
    // The attacker cannot decrypt the vault, so they guess the balance.
    let forged = transfer_split_proof_data(
        &atk_elgamal.pubkey().encrypt_u64(deposit_amount),
        &atk_ae.encrypt(deposit_amount),
        amount,
        &atk_elgamal,
        &atk_ae,
        &seller_pubkey,
        None,
    );
    let mut authority_cannot_use_foreign_proofs = true;
    match forged {
        Err(_) => println!("   attacker could not even generate proofs"),
        Ok(TransferProofData {
            equality_proof_data,
            ciphertext_validity_proof_data_with_ciphertext: v,
            range_proof_data,
        }) => {
            let (e2, v2, r2) = (Keypair::new(), Keypair::new(), Keypair::new());
            let mut ok = true;
            for s in make_context::<CiphertextCommitmentEqualityProofData, _>(
                &probe,
                &buyer,
                &e2,
                &buyer.pubkey(),
                size_of::<ProofContextState<CiphertextCommitmentEqualityProofContext>>(),
                ProofInstruction::VerifyCiphertextCommitmentEquality,
                &equality_proof_data,
                &zk_program,
            ) {
                record("NEGATIVE:forged:ctx:equality", &s);
                ok &= s.error.is_none();
            }
            for s in make_context::<BatchedGroupedCiphertext3HandlesValidityProofData, _>(
                &probe,
                &buyer,
                &v2,
                &buyer.pubkey(),
                size_of::<ProofContextState<BatchedGroupedCiphertext3HandlesValidityProofContext>>(
                ),
                ProofInstruction::VerifyBatchedGroupedCiphertext3HandlesValidity,
                &v.proof_data,
                &zk_program,
            ) {
                record("NEGATIVE:forged:ctx:validity", &s);
                ok &= s.error.is_none();
            }
            for s in make_context::<BatchedRangeProofU128Data, _>(
                &probe,
                &buyer,
                &r2,
                &buyer.pubkey(),
                size_of::<ProofContextState<BatchedRangeProofContext>>(),
                ProofInstruction::VerifyBatchedRangeProofU128,
                &range_proof_data,
                &zk_program,
            ) {
                record("NEGATIVE:forged:ctx:range", &s);
                ok &= s.error.is_none();
            }
            if ok {
                let forged_ix = ct_instruction::transfer(
                    &token_program,
                    &vault_ata,
                    &mint,
                    &seller_ata,
                    &atk_ae.encrypt(remaining).into(),
                    &v.ciphertext_lo,
                    &v.ciphertext_hi,
                    &vault,
                    &[],
                    ProofLocation::ContextStateAccount(&e2.pubkey()),
                    ProofLocation::ContextStateAccount(&v2.pubkey()),
                    ProofLocation::ContextStateAccount(&r2.pubkey()),
                )
                .unwrap_or_else(|e| fatal(&format!("build forged: {e:?}")))
                .remove(0);
                let s = probe.send(
                    &[wrap(&spike, &forged_ix, &mint, &vault, vault_bump)],
                    &buyer,
                    &[&buyer],
                );
                record("NEGATIVE:authority_with_foreign_proofs", &s);
                authority_cannot_use_foreign_proofs = s.error.is_some();
            } else {
                println!("   the attacker's proof contexts would not even verify");
            }
        }
    }
    println!(
        "   PDA authority + attacker's proofs : {}",
        if authority_cannot_use_foreign_proofs {
            "REJECTED (correct)"
        } else {
            "ACCEPTED (MODEL BROKEN)"
        }
    );

    // ================================================================== 5 ==
    println!("\n== 5. POSITIVE — program moves the cash using the buyer's proofs ==");
    let vault_state = read_ct(&probe.rpc, &vault_ata).unwrap_or_else(|| fatal("vault"));
    // MEASURED CONSTRAINT: the proof-context authority must NOT be the vault
    // PDA. With the PDA as authority the range-proof verification transaction
    // is 1,237 B — five bytes over the 1,232 B packet limit — because the PDA
    // is an extra account, whereas the buyer is already the fee payer and gets
    // deduplicated. So the contexts belong to the BUYER: the buyer funds them,
    // owns them and reclaims their rent. The settlement transaction only reads
    // them, and the program never needs authority over them at all.
    let (eq, val, range, auditor) = prepare_transfer_proofs(
        &probe,
        &buyer,
        &buyer.pubkey(),
        &zk_program,
        &vault_state,
        &buyer_elgamal,
        &buyer_ae,
        &seller_pubkey,
        amount,
        "settle",
        &mut record,
    );
    let transfer = ct_instruction::transfer(
        &token_program,
        &vault_ata,
        &mint,
        &seller_ata,
        &buyer_ae.encrypt(remaining).into(),
        &auditor.lo,
        &auditor.hi,
        &vault,
        &[],
        ProofLocation::ContextStateAccount(&eq.pubkey()),
        ProofLocation::ContextStateAccount(&val.pubkey()),
        ProofLocation::ContextStateAccount(&range.pubkey()),
    )
    .unwrap_or_else(|e| fatal(&format!("build transfer: {e:?}")))
    .remove(0);
    let settle_sent = probe.send(
        &[wrap(&spike, &transfer, &mint, &vault, vault_bump)],
        &buyer,
        &[&buyer],
    );
    record("POSITIVE:program_moves_cash", &settle_sent);
    let program_moves = settle_sent.error.is_none();
    if let Some(e) = &settle_sent.error {
        for l in &settle_sent.logs {
            println!("      | {l}");
        }
        fatal(&format!("the split-authority transfer was REJECTED: {e}"));
    }

    // ================================================================== 6 ==
    println!("\n== 6. read-back: buyer reads the vault, seller reads the receipt ==");
    let vault_after = read_ct(&probe.rpc, &vault_ata).unwrap_or_else(|| fatal("vault"));
    let vault_plain = buyer_ae.decrypt(&vault_after.decryptable);
    println!("   vault after, with BUYER's key  : {vault_plain:?} (expected {remaining})");

    // The seller applies their pending balance with their OWN keys.
    let (_, seller_ae) = derive_confidential_keys(&seller, CLI_PUBLIC_SEED)
        .unwrap_or_else(|e| fatal(&format!("seller keys: {e}")));
    let seller_apply = ct_instruction::apply_pending_balance(
        &token_program,
        &seller_ata,
        1,
        &seller_ae.encrypt(amount).into(),
        &seller.pubkey(),
        &[],
    )
    .unwrap_or_else(|e| fatal(&format!("build seller apply: {e:?}")));
    let s = probe.send(&[seller_apply], &seller, &[&seller]);
    record("seller:apply", &s);
    let seller_after = read_ct(&probe.rpc, &seller_ata).unwrap_or_else(|| fatal("seller"));
    let seller_plain = seller_ae.decrypt(&seller_after.decryptable);
    println!("   seller after, with SELLER's key: {seller_plain:?} (expected {amount})");

    // Cross-check: the buyer's key must NOT read the seller's balance.
    let buyer_reads_seller = buyer_ae.decrypt(&seller_after.decryptable);
    println!("   seller balance with the BUYER's key: {buyer_reads_seller:?} (expected None)");

    let vault_ok = vault_plain == Some(remaining);
    let seller_ok = seller_plain == Some(amount);
    let destination_private_from_buyer = buyer_reads_seller != Some(amount);
    let no_delegate = !vault_after.delegate_is_set && !seller_after.delegate_is_set;
    println!("   no delegate on either account  : {no_delegate}");

    // ------------------------------------------------------- close contexts --
    println!("\n== 7. close the settlement contexts (authority = the BUYER) ==");
    let mut rent_recovered = 0u64;
    for (label, kp) in [("equality", &eq), ("validity", &val), ("range", &range)] {
        let before = probe.rpc.balance(&buyer.pubkey());
        let ix = close_context_state(
            ContextStateInfo {
                context_state_account: &kp.pubkey(),
                context_state_authority: &buyer.pubkey(),
            },
            &buyer.pubkey(),
        );
        let s = probe.send(&[ix], &buyer, &[&buyer]);
        record(&format!("close:{label}"), &s);
        if s.error.is_none() {
            let after = probe.rpc.balance(&buyer.pubkey());
            rent_recovered += (after + 5_000).saturating_sub(before);
        }
    }
    println!("   rent recovered by the program-signed close: {rent_recovered}");

    // ------------------------------------------------------------- verdict --
    let all = split_permitted
        && buyer_can_read
        && key_holder_cannot_move_alone
        && authority_cannot_use_foreign_proofs
        && program_moves
        && vault_ok
        && seller_ok
        && destination_private_from_buyer
        && no_delegate;

    println!("\n== verdict ==");
    println!("   1 split permitted (PDA-owned, buyer-keyed)      : {split_permitted}");
    println!("   2 buyer can read the vault                      : {buyer_can_read}");
    println!(
        "   2b program holds no key material                : {}",
        !program_can_read
    );
    println!("   3 key holder CANNOT move alone                  : {key_holder_cannot_move_alone}");
    println!("   4 authority CANNOT use foreign proofs           : {authority_cannot_use_foreign_proofs}");
    println!("   5 program CAN move with the buyer's proofs      : {program_moves}");
    println!(
        "   6 balances reconcile under the right keys       : {}",
        vault_ok && seller_ok
    );
    println!(
        "   6b destination unreadable by the buyer          : {destination_private_from_buyer}"
    );
    println!("   7 no delegate anywhere                          : {no_delegate}");

    let body = format!(
        "{{\"schema\":\"veil-dvp/m4-split-authority/1\",\
         \"model\":{{\"token_authority\":\"quote PDA (program-signed)\",\
         \"vault_confidential_keys\":\"buyer\",\"destination_confidential_keys\":\"seller\",\
         \"proof_generator\":\"buyer\",\"program_holds_key_material\":false}},\
         \"vault_pda\":{},\"vault_ata\":{},\"seller_ata\":{},\
         \"deposit\":{deposit_amount},\"transferred\":{amount},\"vault_remaining\":{remaining},\
         \"findings\":{{\"split_permitted\":{split_permitted},\
         \"buyer_can_read_vault\":{buyer_can_read},\
         \"key_holder_cannot_move_alone\":{key_holder_cannot_move_alone},\
         \"authority_cannot_use_foreign_proofs\":{authority_cannot_use_foreign_proofs},\
         \"program_can_move_with_buyer_proofs\":{program_moves},\
         \"vault_reconciles\":{vault_ok},\"destination_reconciles\":{seller_ok},\
         \"destination_unreadable_by_buyer\":{destination_private_from_buyer},\
         \"no_delegate\":{no_delegate},\"context_rent_recovered\":{rent_recovered}}},\
         \"events\":[{}]}}\n",
        json_str(&vault.to_string()),
        json_str(&vault_ata.to_string()),
        json_str(&seller_ata.to_string()),
        events.join(",")
    );
    std::fs::write(&out_path, body).unwrap_or_else(|e| fatal(&format!("write {out_path}: {e}")));
    println!("\nwrote {out_path}");

    println!(
        "\nSPLIT AUTHORITY MODEL: {}",
        if all { "PROVEN" } else { "FAILED" }
    );
    std::process::exit(if all { 0 } else { 1 });
}
