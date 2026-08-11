//! M4 Phase A — minimal CPI feasibility spike.
//!
//! One question, asked two ways:
//!
//! **A. Does Token-2022 accept the final confidential `Transfer` at all when it
//! arrives by CPI rather than as a top-level instruction?** The proof contexts
//! are prepared and verified first, exactly as in the real flow.
//!
//! **B. Can the source authority be a PDA the calling program signs for?** This
//! is the question that decides whether a confidential cash leg is compatible
//! with `INV-14 (no hidden custody)`. Veil escrows into
//! `PDA(["vault", ...], settlement_program)` and never takes an open-ended
//! delegate. If a confidential transfer could only be authorised by a delegate,
//! that would be a direct conflict — to be documented, not designed around here.
//!
//! Phase B walks a PDA-owned confidential account through its whole life by CPI:
//! configure (with a pubkey-validity proof context), deposit, apply pending,
//! then transfer. Whichever step fails first is the answer, and its exact error
//! and logs are recorded.
//!
//! `tools/m4-cpi-spike` is the wrapper program. It is deliberately **not**
//! `veil-settlement`: a feasibility spike must not touch the M1–M3 programs.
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

/// Wrap an inner instruction for `m4-cpi-spike`.
///
/// The spike takes `[vault_index][bump][inner data]` and
/// `[inner program, mint, ...inner accounts]`, re-marks `inner[vault_index]` as
/// a signer and forwards with `invoke_signed`.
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
        // The PDA cannot be a transaction signer; the spike grants it signer
        // privilege inside the CPI.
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

fn read_ct(
    rpc: &Rpc,
    ata: &Address,
) -> Option<(ElGamalCiphertext, AeCiphertext, PodElGamalPubkey)> {
    let data = rpc.account_data(ata)?;
    let state = StateWithExtensions::<TokenAccountState>::unpack(&data).ok()?;
    let ext = state.get_extension::<ConfidentialTransferAccount>().ok()?;
    Some((
        ext.available_balance.try_into().ok()?,
        ext.decryptable_available_balance.try_into().ok()?,
        ext.elgamal_pubkey,
    ))
}

/// Create a proof-context account and verify a proof into it, splitting the
/// transaction when create+verify would exceed a legacy packet.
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

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 10 {
        eprintln!(
            "usage: m4-cpi-probe <rpc_url> <spike_program_id> <mint> <sender.json> <sender_ata> \
             <recipient.json> <recipient_ata> <vault_ata> <out.json>"
        );
        std::process::exit(2);
    }
    let probe = Probe {
        rpc: Rpc::new(&a[1]),
    };
    let spike: Address = a[2]
        .parse()
        .unwrap_or_else(|_| fatal("bad spike program id"));
    let mint: Address = a[3].parse().unwrap_or_else(|_| fatal("bad mint"));
    let sender = load_keypair(&a[4]);
    let sender_ata: Address = a[5].parse().unwrap_or_else(|_| fatal("bad sender ata"));
    // Loaded to prove the caller controls it; only its ElGamal pubkey (read
    // from the account) is needed to build a transfer to it.
    let _recipient = load_keypair(&a[6]);
    let recipient_ata: Address = a[7].parse().unwrap_or_else(|_| fatal("bad recipient ata"));
    let vault_ata: Address = a[8].parse().unwrap_or_else(|_| fatal("bad vault ata"));
    let out_path = a[9].clone();

    let token_program: Address = spl_token_2022_interface::id();
    let zk_program: Address = solana_zk_elgamal_proof_interface::id();
    let (vault, vault_bump) = Address::find_program_address(&[VAULT_SEED, mint.as_ref()], &spike);
    println!("spike={spike}\nvault_pda={vault} bump={vault_bump}\nvault_ata={vault_ata}");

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
    let show_logs = |s: &Sent| {
        for l in &s.logs {
            println!("      | {l}");
        }
    };

    // =====================================================================
    // PHASE A — the final transfer, by CPI, with an ordinary signer authority
    // =====================================================================
    println!("\n== PHASE A: confidential transfer via CPI, EOA authority ==");
    let (available_ct, decryptable_ct, _) =
        read_ct(&probe.rpc, &sender_ata).unwrap_or_else(|| fatal("sender CT account"));
    let (_, _, recipient_pod) =
        read_ct(&probe.rpc, &recipient_ata).unwrap_or_else(|| fatal("recipient CT account"));
    let recipient_pubkey: ElGamalPubkey = recipient_pod
        .try_into()
        .unwrap_or_else(|_| fatal("recipient elgamal pubkey"));

    let (elgamal, ae_key) = derive_confidential_keys(&sender, CLI_PUBLIC_SEED)
        .unwrap_or_else(|e| fatal(&format!("derive: {e}")));
    let current = ae_key
        .decrypt(&decryptable_ct)
        .unwrap_or_else(|| fatal("decrypt sender balance"));
    let amount = 25_000_000u64; // 25.000000
    let remaining = current
        .checked_sub(amount)
        .unwrap_or_else(|| fatal("insufficient confidential balance"));
    println!("   sender balance={current} transferring={amount} remaining={remaining}");

    let TransferProofData {
        equality_proof_data,
        ciphertext_validity_proof_data_with_ciphertext: validity,
        range_proof_data,
    } = transfer_split_proof_data(
        &available_ct,
        &decryptable_ct,
        amount,
        &elgamal,
        &ae_key,
        &recipient_pubkey,
        None,
    )
    .unwrap_or_else(|_| fatal("proof generation"));

    let eq_kp = Keypair::new();
    let val_kp = Keypair::new();
    let range_kp = Keypair::new();
    let authority = sender.pubkey();
    for s in make_context::<CiphertextCommitmentEqualityProofData, _>(
        &probe,
        &sender,
        &eq_kp,
        &authority,
        size_of::<ProofContextState<CiphertextCommitmentEqualityProofContext>>(),
        ProofInstruction::VerifyCiphertextCommitmentEquality,
        &equality_proof_data,
        &zk_program,
    ) {
        record("A:ctx:equality", &s);
        if s.error.is_some() {
            fatal("equality context");
        }
    }
    for s in make_context::<BatchedGroupedCiphertext3HandlesValidityProofData, _>(
        &probe,
        &sender,
        &val_kp,
        &authority,
        size_of::<ProofContextState<BatchedGroupedCiphertext3HandlesValidityProofContext>>(),
        ProofInstruction::VerifyBatchedGroupedCiphertext3HandlesValidity,
        &validity.proof_data,
        &zk_program,
    ) {
        record("A:ctx:validity", &s);
        if s.error.is_some() {
            fatal("validity context");
        }
    }
    for s in make_context::<BatchedRangeProofU128Data, _>(
        &probe,
        &sender,
        &range_kp,
        &authority,
        size_of::<ProofContextState<BatchedRangeProofContext>>(),
        ProofInstruction::VerifyBatchedRangeProofU128,
        &range_proof_data,
        &zk_program,
    ) {
        record("A:ctx:range", &s);
        if s.error.is_some() {
            fatal("range context");
        }
    }

    let inner = ct_instruction::transfer(
        &token_program,
        &sender_ata,
        &mint,
        &recipient_ata,
        &ae_key.encrypt(remaining).into(),
        &validity.ciphertext_lo,
        &validity.ciphertext_hi,
        &sender.pubkey(),
        &[],
        ProofLocation::ContextStateAccount(&eq_kp.pubkey()),
        ProofLocation::ContextStateAccount(&val_kp.pubkey()),
        ProofLocation::ContextStateAccount(&range_kp.pubkey()),
    )
    .unwrap_or_else(|e| fatal(&format!("build transfer: {e:?}")))
    .remove(0);

    // The EOA is already a transaction signer, so the spike's `invoke_signed`
    // grants it nothing. What this measures is purely whether Token-2022
    // accepts the instruction one call frame deeper.
    let wrapped = wrap(&spike, &inner, &mint, &sender.pubkey(), vault_bump);
    let a_sent = probe.send(&[wrapped], &sender, &[&sender]);
    record("A:transfer_via_cpi", &a_sent);
    show_logs(&a_sent);
    let phase_a_ok = a_sent.error.is_none();
    let a_balance = read_ct(&probe.rpc, &sender_ata)
        .and_then(|(_, d, _)| ae_key.decrypt(&d))
        .unwrap_or(u64::MAX);
    println!("   sender balance after CPI transfer = {a_balance} (expected {remaining})");
    let phase_a_moved = a_balance == remaining;

    for (label, kp) in [
        ("equality", &eq_kp),
        ("validity", &val_kp),
        ("range", &range_kp),
    ] {
        let ix = close_context_state(
            ContextStateInfo {
                context_state_account: &kp.pubkey(),
                context_state_authority: &authority,
            },
            &sender.pubkey(),
        );
        let s = probe.send(&[ix], &sender, &[&sender]);
        record(&format!("A:close:{label}"), &s);
    }

    // =====================================================================
    // PHASE B — the same transfer, sourced from a PDA-owned vault
    // =====================================================================
    println!("\n== PHASE B: PDA-owned vault as the source authority ==");
    println!("   (this is the INV-14 question: escrow vault, no delegate)");

    // The vault's confidential keys cannot be derived from a signature — a PDA
    // has no secret key. They are generated off chain by a custodian keypair
    // instead. WHO that custodian is, and whether that is acceptable, is a
    // Phase B design question this spike deliberately does not answer; it only
    // establishes whether the on-chain path works at all.
    let custodian = Keypair::new();
    let (vault_elgamal, vault_ae): (ElGamalKeypair, AeKey) =
        derive_confidential_keys(&custodian, CLI_PUBLIC_SEED)
            .unwrap_or_else(|e| fatal(&format!("vault key derivation: {e}")));

    let mut phase_b_failed_at: Option<(String, String, Vec<String>)> = None;
    let step = |label: &str, s: &Sent, failed: &mut Option<(String, String, Vec<String>)>| {
        if s.error.is_some() && failed.is_none() {
            *failed = Some((
                label.to_string(),
                s.error.clone().unwrap_or_default(),
                s.logs.clone(),
            ));
        }
    };

    // B0 — reallocate the vault's token account so the confidential-transfer
    // extension fits. An ATA is created at the base size; `ConfigureAccount`
    // rejects it with `InvalidAccountData` until the space exists. The CLI does
    // this silently as the first of the two transactions it sends for
    // `configure-confidential-transfer-account` — which is why this step is easy
    // to miss when reproducing the flow by hand.
    let realloc = spl_token_2022_interface::instruction::reallocate(
        &token_program,
        &vault_ata,
        &sender.pubkey(),
        &vault,
        &[],
        &[spl_token_2022_interface::extension::ExtensionType::ConfidentialTransferAccount],
    )
    .unwrap_or_else(|e| fatal(&format!("build reallocate: {e:?}")));
    let s = probe.send(
        &[wrap(&spike, &realloc, &mint, &vault, vault_bump)],
        &sender,
        &[&sender],
    );
    record("B:reallocate_via_cpi", &s);
    show_logs(&s);
    step("B:reallocate_via_cpi", &s, &mut phase_b_failed_at);

    // B1 — configure the vault's confidential account, by CPI, PDA authority.
    let pv_kp = Keypair::new();
    let pv_proof = build_pubkey_validity_proof_data(&vault_elgamal)
        .unwrap_or_else(|_| fatal("pubkey validity proof"));
    for s in make_context::<PubkeyValidityProofData, _>(
        &probe,
        &sender,
        &pv_kp,
        &vault,
        size_of::<ProofContextState<PubkeyValidityProofContext>>(),
        ProofInstruction::VerifyPubkeyValidity,
        &pv_proof,
        &zk_program,
    ) {
        record("B:ctx:pubkey_validity", &s);
        step("B:ctx:pubkey_validity", &s, &mut phase_b_failed_at);
    }

    let configure = ct_instruction::configure_account(
        &token_program,
        &vault_ata,
        &mint,
        &vault_ae.encrypt(0).into(),
        65_536,
        &vault,
        &[],
        ProofLocation::ContextStateAccount(&pv_kp.pubkey()),
    )
    .unwrap_or_else(|e| fatal(&format!("build configure: {e:?}")))
    .remove(0);
    let s = probe.send(
        &[wrap(&spike, &configure, &mint, &vault, vault_bump)],
        &sender,
        &[&sender],
    );
    record("B:configure_via_cpi", &s);
    show_logs(&s);
    step("B:configure_via_cpi", &s, &mut phase_b_failed_at);

    // B2 — deposit public tokens into the vault's confidential pending balance.
    let deposit_amount = 200_000_000u64; // 200.000000
    if phase_b_failed_at.is_none() {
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
            &sender,
            &[&sender],
        );
        record("B:deposit_via_cpi", &s);
        show_logs(&s);
        step("B:deposit_via_cpi", &s, &mut phase_b_failed_at);
    }

    // B3 — apply the pending balance.
    if phase_b_failed_at.is_none() {
        let apply = ct_instruction::apply_pending_balance(
            &token_program,
            &vault_ata,
            1,
            &vault_ae.encrypt(deposit_amount).into(),
            &vault,
            &[],
        )
        .unwrap_or_else(|e| fatal(&format!("build apply: {e:?}")));
        let s = probe.send(
            &[wrap(&spike, &apply, &mint, &vault, vault_bump)],
            &sender,
            &[&sender],
        );
        record("B:apply_via_cpi", &s);
        show_logs(&s);
        step("B:apply_via_cpi", &s, &mut phase_b_failed_at);
    }

    // B4 — the real question: confidential transfer OUT of the PDA vault, by CPI.
    let mut b_transfer: Option<Sent> = None;
    let mut b_accounts = 0usize;
    if phase_b_failed_at.is_none() {
        let (v_avail, v_dec, _) =
            read_ct(&probe.rpc, &vault_ata).unwrap_or_else(|| fatal("vault CT account"));
        let v_current = vault_ae
            .decrypt(&v_dec)
            .unwrap_or_else(|| fatal("decrypt vault balance"));
        let v_amount = 75_000_000u64;
        let v_remaining = v_current
            .checked_sub(v_amount)
            .unwrap_or_else(|| fatal("vault balance too low"));
        println!("   vault confidential balance={v_current} transferring={v_amount}");

        let TransferProofData {
            equality_proof_data: e2,
            ciphertext_validity_proof_data_with_ciphertext: v2,
            range_proof_data: r2,
        } = transfer_split_proof_data(
            &v_avail,
            &v_dec,
            v_amount,
            &vault_elgamal,
            &vault_ae,
            &recipient_pubkey,
            None,
        )
        .unwrap_or_else(|_| fatal("vault proof generation"));

        let (e2k, v2k, r2k) = (Keypair::new(), Keypair::new(), Keypair::new());
        for s in make_context::<CiphertextCommitmentEqualityProofData, _>(
            &probe,
            &sender,
            &e2k,
            &authority,
            size_of::<ProofContextState<CiphertextCommitmentEqualityProofContext>>(),
            ProofInstruction::VerifyCiphertextCommitmentEquality,
            &e2,
            &zk_program,
        ) {
            record("B:ctx:equality", &s);
            step("B:ctx:equality", &s, &mut phase_b_failed_at);
        }
        for s in make_context::<BatchedGroupedCiphertext3HandlesValidityProofData, _>(
            &probe,
            &sender,
            &v2k,
            &authority,
            size_of::<ProofContextState<BatchedGroupedCiphertext3HandlesValidityProofContext>>(),
            ProofInstruction::VerifyBatchedGroupedCiphertext3HandlesValidity,
            &v2.proof_data,
            &zk_program,
        ) {
            record("B:ctx:validity", &s);
            step("B:ctx:validity", &s, &mut phase_b_failed_at);
        }
        for s in make_context::<BatchedRangeProofU128Data, _>(
            &probe,
            &sender,
            &r2k,
            &authority,
            size_of::<ProofContextState<BatchedRangeProofContext>>(),
            ProofInstruction::VerifyBatchedRangeProofU128,
            &r2,
            &zk_program,
        ) {
            record("B:ctx:range", &s);
            step("B:ctx:range", &s, &mut phase_b_failed_at);
        }

        let inner_b = ct_instruction::transfer(
            &token_program,
            &vault_ata,
            &mint,
            &recipient_ata,
            &vault_ae.encrypt(v_remaining).into(),
            &v2.ciphertext_lo,
            &v2.ciphertext_hi,
            &vault,
            &[],
            ProofLocation::ContextStateAccount(&e2k.pubkey()),
            ProofLocation::ContextStateAccount(&v2k.pubkey()),
            ProofLocation::ContextStateAccount(&r2k.pubkey()),
        )
        .unwrap_or_else(|e| fatal(&format!("build vault transfer: {e:?}")))
        .remove(0);
        b_accounts = inner_b.accounts.len();

        let wrapped_b = wrap(&spike, &inner_b, &mint, &vault, vault_bump);
        let s = probe.send(&[wrapped_b], &sender, &[&sender]);
        record("B:transfer_via_cpi", &s);
        show_logs(&s);
        step("B:transfer_via_cpi", &s, &mut phase_b_failed_at);

        if s.error.is_none() {
            let after = read_ct(&probe.rpc, &vault_ata).and_then(|(_, d, _)| vault_ae.decrypt(&d));
            println!("   vault balance after = {after:?} (expected {v_remaining})");
        }
        b_transfer = Some(s);
    }

    // ------------------------------------------------------------ verdict --
    println!("\n== verdict ==");
    println!(
        "   A: transfer via CPI (EOA authority)  : {}",
        if phase_a_ok { "ACCEPTED" } else { "REJECTED" }
    );
    println!("   A: balance actually moved            : {phase_a_moved}");
    let phase_b_ok = phase_b_failed_at.is_none()
        && b_transfer
            .as_ref()
            .map(|s| s.error.is_none())
            .unwrap_or(false);
    println!(
        "   B: transfer via CPI (PDA authority)  : {}",
        if phase_b_ok { "ACCEPTED" } else { "REJECTED" }
    );
    if let Some((where_, err, _)) = &phase_b_failed_at {
        println!(
            "   B: first failure at {where_}: {}",
            err.lines().next().unwrap_or("")
        );
    }
    println!(
        "   delegate required                    : {}",
        if phase_b_ok {
            "NO — a program-signed PDA authority is sufficient"
        } else {
            "UNDETERMINED — see first failure"
        }
    );

    let bt = b_transfer.as_ref();
    let body = format!(
        "{{\"schema\":\"veil-dvp/m4-cpi-spike/1\",\
         \"wrapper_program\":{},\"vault_pda\":{},\"vault_ata\":{},\
         \"phase_a\":{{\"question\":\"does Token-2022 accept the confidential transfer by CPI\",\
         \"accepted\":{phase_a_ok},\"balance_moved\":{phase_a_moved},\
         \"serialized_bytes\":{},\"accounts\":{},\"writable\":{},\"signers\":{},\"compute_units\":{}}},\
         \"phase_b\":{{\"question\":\"can a program-signed PDA be the source authority (INV-14)\",\
         \"accepted\":{phase_b_ok},\"first_failure\":{},\"first_failure_error\":{},\
         \"instruction_accounts\":{b_accounts},\"serialized_bytes\":{},\"accounts\":{},\
         \"writable\":{},\"signers\":{},\"compute_units\":{},\
         \"delegate_required\":{}}},\
         \"events\":[{}]}}\n",
        json_str(&spike.to_string()),
        json_str(&vault.to_string()),
        json_str(&vault_ata.to_string()),
        a_sent.size,
        a_sent.accounts,
        a_sent.writable,
        a_sent.signers,
        a_sent
            .compute_units
            .map(|c| c.to_string())
            .unwrap_or_else(|| "null".into()),
        phase_b_failed_at
            .as_ref()
            .map(|(w, _, _)| json_str(w))
            .unwrap_or_else(|| "null".into()),
        phase_b_failed_at
            .as_ref()
            .map(|(_, e, _)| json_str(e))
            .unwrap_or_else(|| "null".into()),
        bt.map(|s| s.size).unwrap_or(0),
        bt.map(|s| s.accounts).unwrap_or(0),
        bt.map(|s| s.writable).unwrap_or(0),
        bt.map(|s| s.signers).unwrap_or(0),
        bt.and_then(|s| s.compute_units)
            .map(|c| c.to_string())
            .unwrap_or_else(|| "null".into()),
        if phase_b_ok { "false" } else { "\"undetermined\"" },
        events.join(",")
    );
    std::fs::write(&out_path, body).unwrap_or_else(|e| fatal(&format!("write {out_path}: {e}")));
    println!("\nwrote {out_path}");

    // Phase A must pass. Phase B is a FINDING, not a gate: a rejection there is
    // a real answer about the authority model, to be documented rather than
    // designed around by weakening INV-14.
    println!(
        "\nCPI SPIKE: phase A {} · phase B {}",
        if phase_a_ok && phase_a_moved {
            "PASS"
        } else {
            "FAIL"
        },
        if phase_b_ok {
            "PASS"
        } else {
            "REJECTED (recorded)"
        }
    );
    std::process::exit(if phase_a_ok && phase_a_moved { 0 } else { 1 });
}
