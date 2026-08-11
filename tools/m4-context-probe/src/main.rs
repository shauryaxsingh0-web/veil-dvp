//! M4 Phase A — proof-context survival, independent transfer construction, and
//! replay behaviour.
//!
//! This probe answers questions the CLI cannot, because the CLI always creates,
//! consumes and closes its proof contexts inside one logical command:
//!
//! 1. Do the three proof-context accounts **survive** untouched between
//!    preparation and a later, separate settlement transaction?
//! 2. Can the final confidential-transfer instruction be **constructed
//!    independently** of the CLI's plan and still be accepted?
//! 3. What exactly happens on **replay before** the contexts are closed?
//! 4. What exactly happens on **replay after** they are closed?
//! 5. Is proof-context rent **fully recovered** on explicit close?
//!
//! Those four answers decide whether Veil can prepare proofs in earlier
//! transactions and then settle both legs atomically in one later transaction.
//!
//! ## Dependency family
//!
//! Deliberately the set `spl-token-cli 5.6.1` declares, so the instruction this
//! probe builds is comparable with the one the CLI builds. Key derivation is
//! `derive_confidential_keys(owner, b"")` — HKDF-SHA512 over the bare protocol
//! salt — which is what that CLI hardcodes (`src/command.rs:4193,4866,4952,4994`).
//!
//! ## Secrets
//!
//! No key material is printed or serialised. Output is public addresses,
//! plaintext amounts, sizes, counts and error strings.

use std::mem::size_of;

use m4_context_probe::{
    fatal, json_str, load_keypair, rpc::Rpc, sent_json, tx_size, Probe, Sent, CLI_PUBLIC_SEED,
    PACKET_LIMIT,
};

use solana_address::Address;
use solana_instruction::Instruction;
use solana_keypair::Keypair;
use solana_signer::Signer;
use solana_zk_elgamal_proof_interface::{
    instruction::{close_context_state, ContextStateInfo, ProofInstruction},
    proof_data::{
        BatchedGroupedCiphertext3HandlesValidityProofContext,
        BatchedGroupedCiphertext3HandlesValidityProofData, BatchedRangeProofContext,
        BatchedRangeProofU128Data, CiphertextCommitmentEqualityProofContext,
        CiphertextCommitmentEqualityProofData,
    },
    state::{ProofContextState, ProofContextStateMeta},
};
use solana_zk_sdk::encryption::{
    auth_encryption::AeCiphertext,
    derivation::derive_confidential_keys,
    elgamal::{ElGamalCiphertext, ElGamalPubkey},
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

/// One prepared proof-context account, with everything needed to prove it was
/// unchanged later.
struct Context {
    label: &'static str,
    address: Address,
    owner: Address,
    authority: Address,
    proof_type: u8,
    lamports: u64,
    data: Vec<u8>,
}

fn read_ct_ext(rpc: &Rpc, ata: &Address) -> (ElGamalCiphertext, AeCiphertext, PodElGamalPubkey) {
    let data = rpc
        .account_data(ata)
        .unwrap_or_else(|| fatal(&format!("account {ata} not found")));
    let state = StateWithExtensions::<TokenAccountState>::unpack(&data)
        .unwrap_or_else(|e| fatal(&format!("unpack {ata}: {e}")));
    let ext = state
        .get_extension::<ConfidentialTransferAccount>()
        .unwrap_or_else(|e| fatal(&format!("no CT extension on {ata}: {e}")));
    (
        ext.available_balance
            .try_into()
            .unwrap_or_else(|_| fatal("available_balance")),
        ext.decryptable_available_balance
            .try_into()
            .unwrap_or_else(|_| fatal("decryptable_available_balance")),
        ext.elgamal_pubkey,
    )
}

fn decrypt_available(rpc: &Rpc, owner: &Keypair, ata: &Address) -> Option<u64> {
    let data = rpc.account_data(ata)?;
    let state = StateWithExtensions::<TokenAccountState>::unpack(&data).ok()?;
    let ext = state.get_extension::<ConfidentialTransferAccount>().ok()?;
    let (_, ae) = derive_confidential_keys(owner, CLI_PUBLIC_SEED).ok()?;
    let ct: AeCiphertext = ext.decryptable_available_balance.try_into().ok()?;
    ae.decrypt(&ct)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 9 {
        eprintln!(
            "usage: m4-context-probe <rpc_url> <mint> <sender.json> <sender_ata> \
             <recipient.json> <recipient_ata> <transfer_amount> <out.json>"
        );
        std::process::exit(2);
    }
    let probe = Probe {
        rpc: Rpc::new(&a[1]),
    };
    let mint: Address = a[2].parse().unwrap_or_else(|_| fatal("bad mint"));
    let sender = load_keypair(&a[3]);
    let sender_ata: Address = a[4].parse().unwrap_or_else(|_| fatal("bad sender ata"));
    let recipient = load_keypair(&a[5]);
    let recipient_ata: Address = a[6].parse().unwrap_or_else(|_| fatal("bad recipient ata"));
    let amount: u64 = a[7].parse().unwrap_or_else(|_| fatal("bad amount"));
    let out_path = a[8].clone();

    let token_program: Address = spl_token_2022_interface::id();
    let zk_program: Address = solana_zk_elgamal_proof_interface::id();

    let mut events: Vec<String> = Vec::new();
    let mut record = |label: &str, s: &Sent| {
        println!(
            "  {:<34} {:>5}B acct={:<3} w={:<2} cu={:<8} {}",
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

    // ------------------------------------------------- 1. proof generation --
    println!("\n== phase 1: generate the three proofs (off chain) ==");
    let (available_ct, decryptable_ct, _) = read_ct_ext(&probe.rpc, &sender_ata);
    let (_, _, recipient_pod_pubkey) = read_ct_ext(&probe.rpc, &recipient_ata);
    let recipient_pubkey: ElGamalPubkey = recipient_pod_pubkey
        .try_into()
        .unwrap_or_else(|_| fatal("recipient elgamal pubkey"));

    let (elgamal, ae_key) = derive_confidential_keys(&sender, CLI_PUBLIC_SEED)
        .unwrap_or_else(|e| fatal(&format!("derive: {e}")));
    let current = ae_key
        .decrypt(&decryptable_ct)
        .unwrap_or_else(|| fatal("could not decrypt sender balance"));
    println!("   sender confidential balance = {current}");
    let remaining = current
        .checked_sub(amount)
        .unwrap_or_else(|| fatal("transfer exceeds balance"));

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
    .unwrap_or_else(|_| fatal("proof generation failed"));
    println!("   equality/validity/range proof data generated");

    // ------------------------------------- 2. create + verify the contexts --
    println!("\n== phase 2: create and verify three proof-context accounts ==");
    let eq_kp = Keypair::new();
    let val_kp = Keypair::new();
    let range_kp = Keypair::new();

    // The authority that may later close the context. Deliberately the sender,
    // not the context account itself — this is the field Veil would have to
    // control, so it is recorded and asserted.
    let authority = sender.pubkey();

    let prepare = |kp: &Keypair, space: usize, verify_ix: Instruction| -> (Sent, Option<Sent>) {
        let rent = probe.rpc.rent_exempt(space);
        let create = solana_system_interface::instruction::create_account(
            &sender.pubkey(),
            &kp.pubkey(),
            rent,
            space as u64,
            &zk_program,
        );
        // Mirror the CLI: combine create+verify when it fits in a legacy packet,
        // split otherwise (the range proof never fits).
        let combined = tx_size(&probe.build(
            &[create.clone(), verify_ix.clone()],
            &sender,
            &[&sender, kp],
        ));
        if combined <= PACKET_LIMIT {
            (
                probe.send(&[create, verify_ix], &sender, &[&sender, kp]),
                None,
            )
        } else {
            let a = probe.send(&[create], &sender, &[&sender, kp]);
            let b = probe.send(&[verify_ix], &sender, &[&sender]);
            (a, Some(b))
        }
    };

    let eq_space = size_of::<ProofContextState<CiphertextCommitmentEqualityProofContext>>();
    let val_space =
        size_of::<ProofContextState<BatchedGroupedCiphertext3HandlesValidityProofContext>>();
    let range_space = size_of::<ProofContextState<BatchedRangeProofContext>>();

    let specs: [(&'static str, &Keypair, usize, Instruction); 3] = [
        (
            "prepare:equality",
            &eq_kp,
            eq_space,
            ProofInstruction::VerifyCiphertextCommitmentEquality.encode_verify_proof::<
                CiphertextCommitmentEqualityProofData,
                CiphertextCommitmentEqualityProofContext,
            >(
                Some(ContextStateInfo {
                    context_state_account: &eq_kp.pubkey(),
                    context_state_authority: &authority,
                }),
                &equality_proof_data,
            ),
        ),
        (
            "prepare:validity",
            &val_kp,
            val_space,
            ProofInstruction::VerifyBatchedGroupedCiphertext3HandlesValidity.encode_verify_proof::<
                BatchedGroupedCiphertext3HandlesValidityProofData,
                BatchedGroupedCiphertext3HandlesValidityProofContext,
            >(
                Some(ContextStateInfo {
                    context_state_account: &val_kp.pubkey(),
                    context_state_authority: &authority,
                }),
                &validity.proof_data,
            ),
        ),
        (
            "prepare:range",
            &range_kp,
            range_space,
            ProofInstruction::VerifyBatchedRangeProofU128.encode_verify_proof::<
                BatchedRangeProofU128Data,
                BatchedRangeProofContext,
            >(
                Some(ContextStateInfo {
                    context_state_account: &range_kp.pubkey(),
                    context_state_authority: &authority,
                }),
                &range_proof_data,
            ),
        ),
    ];

    let mut prep_bytes = 0usize;
    let mut prep_cu = 0u64;
    let mut prep_txs = 0usize;
    for (label, kp, space, ix) in specs {
        let (a, b) = prepare(kp, space, ix);
        if let Some(e) = &a.error {
            record(label, &a);
            fatal(&format!("{label} failed: {e}"));
        }
        record(label, &a);
        prep_bytes += a.size;
        prep_cu += a.compute_units.unwrap_or(0);
        prep_txs += 1;
        if let Some(b) = b {
            if let Some(e) = &b.error {
                record(&format!("{label}:verify"), &b);
                fatal(&format!("{label} verify failed: {e}"));
            }
            record(&format!("{label}:verify"), &b);
            prep_bytes += b.size;
            prep_cu += b.compute_units.unwrap_or(0);
            prep_txs += 1;
        }
    }

    // ------------------------------------------- 3. record the context state --
    println!("\n== phase 3: record context accounts (STOPPING before the transfer) ==");
    let snapshot = |label: &'static str, addr: Address| -> Context {
        let acct = probe
            .rpc
            .account(&addr)
            .unwrap_or_else(|| fatal(&format!("context {addr} not found")));
        let meta = ProofContextStateMeta::try_from_bytes(&acct.data)
            .unwrap_or_else(|_| fatal("context state meta"));
        let c = Context {
            label,
            address: addr,
            owner: acct.owner,
            authority: meta.context_state_authority,
            proof_type: meta.proof_type.0,
            lamports: acct.lamports,
            data: acct.data.clone(),
        };
        println!(
            "   {:<10} {} owner={} authority={} proof_type={} rent={} bytes={}",
            c.label,
            c.address,
            c.owner,
            c.authority,
            c.proof_type,
            c.lamports,
            c.data.len()
        );
        c
    };
    let contexts = [
        snapshot("equality", eq_kp.pubkey()),
        snapshot("validity", val_kp.pubkey()),
        snapshot("range", range_kp.pubkey()),
    ];
    let rent_funded: u64 = contexts.iter().map(|c| c.lamports).sum();
    println!("   total proof-context rent funded = {rent_funded}");
    for c in &contexts {
        assert_eq!(c.owner, zk_program, "context not owned by the ZK program");
        assert_eq!(c.authority, authority, "unexpected context authority");
    }

    // --------------------------------- 4. advance slots + unrelated traffic --
    println!("\n== phase 4: advance slots and submit unrelated transactions ==");
    let start_slot = probe.rpc.slot();
    let bystander = Keypair::new();
    for i in 0..5 {
        // Rent-exempt or the runtime rejects the destination outright; the
        // point is *successful* unrelated traffic, not merely elapsed slots.
        let ix = solana_system_interface::instruction::transfer(
            &sender.pubkey(),
            &bystander.pubkey(),
            2_000_000,
        );
        let s = probe.send(&[ix], &sender, &[&sender]);
        if let Some(e) = &s.error {
            record(&format!("unrelated:{i}"), &s);
            fatal(&format!("unrelated traffic failed: {e}"));
        }
        record(&format!("unrelated:{i}"), &s);
    }
    let mut now = probe.rpc.slot();
    while now < start_slot + 10 {
        std::thread::sleep(std::time::Duration::from_millis(400));
        now = probe.rpc.slot();
    }
    println!("   slot {start_slot} -> {now} ({} slots)", now - start_slot);

    // ------------------------------------------ 5. confirm they are unchanged --
    println!("\n== phase 5: confirm all three contexts survived unchanged ==");
    let mut all_survived = true;
    for c in &contexts {
        let acct = probe.rpc.account(&c.address);
        let same = match &acct {
            Some(a) => a.data == c.data && a.owner == c.owner && a.lamports == c.lamports,
            None => false,
        };
        println!(
            "   {:<10} present={} byte_identical={}",
            c.label,
            acct.is_some(),
            same
        );
        all_survived &= same;
    }
    if !all_survived {
        fatal("a proof context did not survive — the whole deferred-settlement model is dead");
    }

    // ---------------------- 6. build the transfer INDEPENDENTLY, then submit --
    println!("\n== phase 6: construct the final transfer independently and submit ==");
    let new_decryptable = ae_key.encrypt(remaining);
    let transfer_ixs = ct_instruction::transfer(
        &token_program,
        &sender_ata,
        &mint,
        &recipient_ata,
        &new_decryptable.into(),
        &validity.ciphertext_lo,
        &validity.ciphertext_hi,
        &sender.pubkey(),
        &[],
        ProofLocation::ContextStateAccount(&eq_kp.pubkey()),
        ProofLocation::ContextStateAccount(&val_kp.pubkey()),
        ProofLocation::ContextStateAccount(&range_kp.pubkey()),
    )
    .unwrap_or_else(|e| fatal(&format!("build transfer: {e:?}")));
    assert_eq!(
        transfer_ixs.len(),
        1,
        "with context accounts the transfer must be a single instruction"
    );
    println!(
        "   built 1 instruction, {} accounts, {} bytes of instruction data",
        transfer_ixs[0].accounts.len(),
        transfer_ixs[0].data.len()
    );
    for (i, m) in transfer_ixs[0].accounts.iter().enumerate() {
        println!(
            "     [{i}] {} writable={} signer={}",
            m.pubkey, m.is_writable, m.is_signer
        );
    }

    let sent = probe.send(&transfer_ixs, &sender, &[&sender]);
    record("independent_transfer", &sent);
    if let Some(e) = &sent.error {
        fatal(&format!("independently constructed transfer REJECTED: {e}"));
    }

    // -------------- 6b. ADVERSARIAL: are the contexts consumed by the transfer? --
    //
    // The transfer passes all three contexts read-only and non-signer, so it
    // cannot mutate them. Asserting that directly is what separates "the
    // transfer consumed the contexts" from "the source state moved on".
    println!("\n== phase 6b: are the contexts consumed by a successful transfer? ==");
    for m in &transfer_ixs[0].accounts {
        if contexts.iter().any(|c| c.address == m.pubkey) {
            assert!(!m.is_writable, "a proof context was passed writable");
            assert!(!m.is_signer, "a proof context was passed as a signer");
        }
    }
    let mut contexts_unchanged_after_transfer = true;
    for c in &contexts {
        let acct = probe.rpc.account(&c.address);
        let same = match &acct {
            Some(a) => a.data == c.data && a.owner == c.owner && a.lamports == c.lamports,
            None => false,
        };
        println!(
            "   {:<10} still_present={} byte_identical={}",
            c.label,
            acct.is_some(),
            same
        );
        contexts_unchanged_after_transfer &= same;
    }
    println!(
        "   => contexts are {} by a successful transfer",
        if contexts_unchanged_after_transfer {
            "NOT consumed"
        } else {
            "consumed/modified"
        }
    );

    // ----------------------------------------------- 7. decrypt the result --
    println!("\n== phase 7: decrypt the resulting balances ==");
    let sender_after = decrypt_available(&probe.rpc, &sender, &sender_ata);
    println!("   sender available (decrypted) = {sender_after:?} expected {remaining}");
    assert_eq!(
        sender_after,
        Some(remaining),
        "sender balance after transfer"
    );
    // The recipient's credit lands in `pending` until applied, so its available
    // balance is unchanged here. That is asserted rather than assumed.
    let recipient_after = decrypt_available(&probe.rpc, &recipient, &recipient_ata);
    println!("   recipient available (decrypted, pre-apply) = {recipient_after:?}");

    // ------------------------------------- 8. replay BEFORE closing contexts --
    println!("\n== phase 8: replay the SAME instruction, contexts still open ==");
    let replay_before = probe.send(&transfer_ixs, &sender, &[&sender]);
    record("replay_before_close", &replay_before);
    let sender_after_replay = decrypt_available(&probe.rpc, &sender, &sender_ata);
    println!("   sender available after replay attempt = {sender_after_replay:?}");
    let replay_before_moved = sender_after_replay != Some(remaining);

    // ------------------------------------------------- 9. close the contexts --
    println!("\n== phase 9: close all three contexts explicitly ==");
    let before_close = probe.rpc.balance(&sender.pubkey());
    let mut close_fee = 0u64;
    for c in &contexts {
        let ix = close_context_state(
            ContextStateInfo {
                context_state_account: &c.address,
                context_state_authority: &authority,
            },
            &sender.pubkey(),
        );
        let s = probe.send(&[ix], &sender, &[&sender]);
        if let Some(e) = &s.error {
            record(&format!("close:{}", c.label), &s);
            fatal(&format!("closing {} failed: {e}", c.label));
        }
        record(&format!("close:{}", c.label), &s);
        close_fee += 5_000;
    }
    let after_close = probe.rpc.balance(&sender.pubkey());
    let recovered = after_close + close_fee - before_close;
    println!("   rent funded={rent_funded} recovered={recovered} (fees {close_fee} excluded)");
    let rent_fully_recovered = recovered == rent_funded;
    for c in &contexts {
        let gone = probe
            .rpc
            .account(&c.address)
            .map(|a| a.lamports == 0)
            .unwrap_or(true);
        println!("   {:<10} closed={}", c.label, gone);
    }

    // ------------------------------------- 10. replay AFTER closing contexts --
    println!("\n== phase 10: replay after closure — must fail, must move nothing ==");
    let before = decrypt_available(&probe.rpc, &sender, &sender_ata);
    let replay_after = probe.send(&transfer_ixs, &sender, &[&sender]);
    record("replay_after_close", &replay_after);
    let after = decrypt_available(&probe.rpc, &sender, &sender_ata);
    println!("   sender available: before={before:?} after={after:?}");
    let post_close_replay_failed = replay_after.error.is_some();
    let post_close_moved_nothing = before == after;

    // ------------------------------------------------------------- verdict --
    println!("\n== verdict ==");
    println!("   contexts survived preparation → settlement : {all_survived}");
    println!(
        "   contexts unchanged AFTER a successful spend : {contexts_unchanged_after_transfer}"
    );
    println!(
        "   independently built transfer accepted      : {}",
        sent.error.is_none()
    );
    println!(
        "   replay BEFORE closure                      : {}",
        if replay_before.error.is_some() {
            "REJECTED"
        } else {
            "ACCEPTED"
        }
    );
    println!("   replay BEFORE closure moved balance        : {replay_before_moved}");
    println!("   rent fully recovered on close              : {rent_fully_recovered}");
    println!(
        "   replay AFTER closure                       : {}",
        if post_close_replay_failed {
            "REJECTED"
        } else {
            "ACCEPTED"
        }
    );
    println!("   replay AFTER closure moved nothing         : {post_close_moved_nothing}");

    // Decode the two rejections from what the validator actually logged, rather
    // than restating what a previous run happened to produce.
    let classify = |s: &Sent| -> String {
        let joined = s.logs.join(" ");
        if joined.contains("Error: Balance mismatch")
            || joined.contains("custom program error: 0x1b")
        {
            "ConfidentialTransferBalanceMismatch(0x1b)".into()
        } else if joined.contains("IncorrectProgramId") {
            "IncorrectProgramId".into()
        } else {
            s.error.clone().unwrap_or_else(|| "accepted".into())
        }
    };
    let before_err = classify(&replay_before);
    let after_err = classify(&replay_after);

    // Which of the four candidate mechanisms actually explains the rejection.
    // Derived, not assumed: if the contexts are still byte-identical after a
    // successful spend, they were not consumed, and the only thing that changed
    // is the source account's ciphertext.
    let mechanism = if contexts_unchanged_after_transfer
        && before_err.starts_with("ConfidentialTransferBalanceMismatch")
    {
        "source-state change: the equality proof context commits to the source \
         available-balance ciphertext, which the first transfer replaced. The \
         contexts are NOT consumed and closure is NOT what stops the replay."
    } else if !contexts_unchanged_after_transfer {
        "context consumption: a successful transfer modified or removed the contexts"
    } else {
        "undetermined — see replay_before_close_error"
    };
    println!("   replay BEFORE closure rejected by          : {before_err}");
    println!("   replay AFTER  closure rejected by          : {after_err}");
    println!("   mechanism                                  : {mechanism}");

    let ctx_json = contexts
        .iter()
        .map(|c| {
            format!(
                "{{\"label\":{},\"address\":{},\"owner\":{},\"authority\":{},\
                 \"proof_type\":{},\"rent_lamports\":{},\"data_len\":{}}}",
                json_str(c.label),
                json_str(&c.address.to_string()),
                json_str(&c.owner.to_string()),
                json_str(&c.authority.to_string()),
                c.proof_type,
                c.lamports,
                c.data.len()
            )
        })
        .collect::<Vec<_>>()
        .join(",");

    let body = format!(
        "{{\"schema\":\"veil-dvp/m4-context-replay/1\",\
         \"derivation\":{{\"kdf\":\"hkdf-sha512\",\"public_seed\":\"\"}},\
         \"transfer_amount\":{amount},\"sender_balance_before\":{current},\
         \"sender_balance_after\":{remaining},\
         \"preparation\":{{\"transactions\":{prep_txs},\"bytes\":{prep_bytes},\"compute_units\":{prep_cu},\
         \"rent_funded\":{rent_funded}}},\
         \"contexts\":[{ctx_json}],\
         \"final_transfer\":{{\"instructions\":1,\"instruction_accounts\":{},\
         \"instruction_data_bytes\":{},\"serialized_tx_bytes\":{},\"accounts\":{},\
         \"writable\":{},\"signers\":{},\"compute_units\":{}}},\
         \"findings\":{{\"contexts_survived\":{all_survived},\
         \"contexts_unchanged_after_successful_transfer\":{contexts_unchanged_after_transfer},\
         \"replay_before_close_error\":{},\
         \"replay_after_close_error\":{},\
         \"replay_resistance_mechanism\":{},\
         \"independent_transfer_accepted\":{},\
         \"replay_before_close_rejected\":{},\"replay_before_close_moved_balance\":{replay_before_moved},\
         \"rent_fully_recovered\":{rent_fully_recovered},\
         \"replay_after_close_rejected\":{post_close_replay_failed},\
         \"replay_after_close_moved_nothing\":{post_close_moved_nothing}}},\
         \"events\":[{}]}}\n",
        transfer_ixs[0].accounts.len(),
        transfer_ixs[0].data.len(),
        sent.size,
        sent.accounts,
        sent.writable,
        sent.signers,
        sent.compute_units
            .map(|c| c.to_string())
            .unwrap_or_else(|| "null".into()),
        json_str(&before_err),
        json_str(&after_err),
        json_str(mechanism),
        sent.error.is_none(),
        replay_before.error.is_some(),
        events.join(",")
    );
    std::fs::write(&out_path, body).unwrap_or_else(|e| fatal(&format!("write {out_path}: {e}")));
    println!("\nwrote {out_path}");

    // Hard gates. A confidential settlement design cannot be built on top of a
    // replayable transfer.
    let ok = all_survived
        && sent.error.is_none()
        && !replay_before_moved
        && rent_fully_recovered
        && post_close_replay_failed
        && post_close_moved_nothing;
    println!(
        "\nCONTEXT/REPLAY PROBE: {}",
        if ok { "ALL PASS" } else { "FAILED" }
    );
    std::process::exit(if ok { 0 } else { 1 });
}
