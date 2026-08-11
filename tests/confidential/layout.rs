//! M4 Phase A — does a confidential cash leg actually fit alongside the hooked
//! bond leg, in one transaction?
//!
//! The earlier answer — "538 bytes used, so 694 bytes spare" — was not a valid
//! headroom figure. It measured a bare `spl-token` confidential transfer, which
//! carries none of Veil's accounts: no bond leg, no vaults, no quote, no config,
//! no compliance PDAs. This file replaces that arithmetic with a **serialized
//! transaction**.
//!
//! Two things are measured here rather than assumed:
//!
//! * the **bond leg's real compute cost**, taken from a settlement executed in
//!   LiteSVM against the hook-enabled fixture, and
//! * the **serialized size** of the projected confidential settlement, built
//!   with the complete account list and compiled both as a legacy transaction
//!   and as a v0 transaction with an address lookup table.
//!
//! What remains a projection is clearly labelled as one: the confidential-leg
//! compute figure comes from `artifacts/m4-cpi-spike.json` (measured on a real
//! validator, via CPI, with a PDA authority). `settle_confidential` now exists
//! but has not yet been executed against a validator, so the SIZE here is a
//! serialized measurement of the real account list while the CU total remains a
//! projection over measured parts.
//!
//! The layout now carries FOUR proof contexts: the three standard transfer
//! proofs plus the INV-22 amount binding. The old 944 B / 701 B figures are
//! superseded and must not be reused.

use anchor_lang::prelude::AccountMeta;
use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::solana_program::pubkey::Pubkey;
use solana_message::{v0, AddressLookupTableAccount, Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;
use veil_tests::dvp::{settle_public_ix, Dvp};
use veil_tests::hook::transfer_extra_accounts;

const QID: [u8; 32] = [7u8; 32];
/// Legacy transactions cap here. v0 transactions cap at the same packet size;
/// the saving comes from lookup-table addresses costing 1 byte instead of 32.
const PACKET_LIMIT: usize = 1232;

/// Measured on a real validator by `scripts/run-m4-cpi-spike.sh`: the
/// confidential Token-2022 transfer, consuming three pre-verified proof
/// contexts, invoked **by CPI** with a **program-signed PDA** as the source
/// authority. See `artifacts/m4-cpi-spike.json`.
const CONFIDENTIAL_LEG_CU_VIA_CPI: u64 = 19_418;

/// The default per-transaction compute limit.
const DEFAULT_CU_LIMIT: u64 = 200_000;
/// The ceiling a `SetComputeUnitLimit` instruction can raise it to.
const MAX_CU_LIMIT: u64 = 1_400_000;

fn compute_budget_ix(units: u32) -> Instruction {
    // ComputeBudget111111111111111111111111111111
    let program = Pubkey::new_from_array([
        3, 6, 70, 111, 229, 33, 23, 50, 255, 236, 173, 186, 114, 195, 155, 231, 188, 140, 229, 187,
        197, 247, 18, 107, 44, 67, 155, 58, 64, 0, 0, 0,
    ]);
    let mut data = vec![2u8]; // SetComputeUnitLimit
    data.extend_from_slice(&units.to_le_bytes());
    Instruction::new_with_bytes(program, &data, vec![])
}

fn sizes(tx: &VersionedTransaction) -> usize {
    bincode::serialize(tx).expect("serialize").len()
}

fn account_stats(msg: &VersionedMessage) -> (usize, usize, usize) {
    let statics = msg.static_account_keys().len();
    let loaded = match msg {
        VersionedMessage::Legacy(_) => 0,
        VersionedMessage::V0(m) => m
            .address_table_lookups
            .iter()
            .map(|l| l.writable_indexes.len() + l.readonly_indexes.len())
            .sum(),
    };
    let header = msg.header();
    let sig = header.num_required_signatures as usize;
    let writable_static = (0..statics)
        .filter(|&i| {
            (i < sig - header.num_readonly_signed_accounts as usize)
                || (i >= sig && i < statics - header.num_readonly_unsigned_accounts as usize)
        })
        .count();
    let writable_loaded: usize = match msg {
        VersionedMessage::Legacy(_) => 0,
        VersionedMessage::V0(m) => m
            .address_table_lookups
            .iter()
            .map(|l| l.writable_indexes.len())
            .sum(),
    };
    (statics + loaded, writable_static + writable_loaded, sig)
}

/// One hooked settlement: measured compute, and the total number of *bump
/// misses* across every PDA that is re-derived at runtime.
///
/// A "miss" is one wasted `create_program_address` attempt inside
/// `find_program_address`, i.e. `255 - canonical_bump`. Each costs roughly
/// 1,500 CU.
fn sample_settlement() -> (u64, u16) {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");
    let quote = d.quote_key(&QID);

    // Every PDA searched with `find_program_address` while this transaction
    // executes. `config` and `quote` are NOT here: they carry stored bumps
    // (`bump = config.bump`), so they cost one `create_program_address` each.
    let registry = veil_tests::hook::registry_pda(&d.bond_mint);
    let searched: [(u8, &str); 6] = [
        // veil-settlement: both vaults use a bare `bump`.
        (
            Pubkey::find_program_address(
                &[b"vault", quote.as_ref(), d.bond_mint.as_ref()],
                &veil_settlement::ID,
            )
            .1,
            "bond_vault",
        ),
        (
            Pubkey::find_program_address(
                &[b"vault", quote.as_ref(), d.cash_mint.as_ref()],
                &veil_settlement::ID,
            )
            .1,
            "cash_vault",
        ),
        // eligibility-hook: the ELAM address check.
        (
            Pubkey::find_program_address(
                &[b"extra-account-metas", d.bond_mint.as_ref()],
                &eligibility_hook::ID,
            )
            .1,
            "elam",
        ),
        // Token-2022 resolving the ELAM seed recipes, before the hook runs.
        (
            Pubkey::find_program_address(
                &[b"registry", d.bond_mint.as_ref()],
                &eligibility_hook::ID,
            )
            .1,
            "registry",
        ),
        (
            Pubkey::find_program_address(
                &[b"participant", registry.as_ref(), quote.as_ref()],
                &eligibility_hook::ID,
            )
            .1,
            "participant(source)",
        ),
        (
            Pubkey::find_program_address(
                &[b"participant", registry.as_ref(), d.buyer.pubkey().as_ref()],
                &eligibility_hook::ID,
            )
            .1,
            "participant(dest)",
        ),
    ];
    let misses: u16 = searched.iter().map(|(b, _)| 255 - *b as u16).sum();

    let ix = settle_public_ix(
        &d.buyer.pubkey(),
        &quote,
        &d.bond_mint,
        &d.cash_mint,
        &d.buyer_bond,
        &d.seller_cash,
        d.bond_extras(&quote, &d.buyer.pubkey()),
    );
    let buyer = d.buyer.insecure_clone();
    let meta = d
        .env
        .send_metered(&[ix], &buyer, &[])
        .expect("hooked settlement must succeed");
    (meta.compute_units_consumed, misses)
}

/// The bond leg's compute cost, measured — and **not a single number**.
///
/// A first pass reported one figure and got a different one on the next run:
/// 87,882 … 144,899 CU for a byte-identical instruction. That is not noise.
///
/// Six PDAs are searched with `find_program_address` while this transaction
/// executes — the two `settle_public` vaults, which are declared with a bare
/// `bump`:
///
/// ```ignore
/// seeds = [VAULT_SEED, quote.key().as_ref(), bond_mint.key().as_ref()],
/// bump,
/// ```
///
/// and four on the compliance path: the hook's own ELAM address check, plus the
/// registry and two participant PDAs that Token-2022 resolves from the ELAM seed
/// recipes before the hook is even called. Each search costs roughly 1,500 CU
/// per bump it has to try, and the canonical bump depends on the addresses,
/// which are random per fixture.
///
/// This is safe — canonical derivation cannot be spoofed — but it makes the
/// compute cost a **distribution**, and a settlement must budget for the worst
/// case, not the mean.
///
/// Storing the vault bumps at `create_quote` and using `bump = quote.vault_bump`
/// would remove two of the six. The other four live in Token-2022 and the hook's
/// account-resolution contract and are not ours to remove. Either way this is a
/// Phase C change, deliberately not made here: M1–M3 behaviour stays untouched.
#[test]
fn hooked_settlement_compute_is_a_range_not_a_point() {
    let samples: Vec<(u64, u16)> = (0..8).map(|_| sample_settlement()).collect();
    let cus: Vec<u64> = samples.iter().map(|s| s.0).collect();
    let min = *cus.iter().min().unwrap();
    let max = *cus.iter().max().unwrap();
    let mean = cus.iter().sum::<u64>() / cus.len() as u64;

    println!("settle_public (hooked bond + public cash), 8 samples:");
    for (cu, misses) in &samples {
        println!("   {cu:>7} CU   bump_misses={misses}");
    }
    println!("   min={min} max={max} mean={mean} spread={}", max - min);

    // The causal claim, checked rather than asserted in prose: cost per miss
    // should land near the ~1,500 CU a `create_program_address` attempt costs.
    // Reported, not asserted on — eight samples is too few to pin a slope, and
    // a flaky test would be worse than an honest print.
    let (lo, hi) = (
        samples.iter().min_by_key(|s| s.1).unwrap(),
        samples.iter().max_by_key(|s| s.1).unwrap(),
    );
    if hi.1 > lo.1 {
        let per_miss = (hi.0 as f64 - lo.0 as f64) / (hi.1 as f64 - lo.1 as f64);
        println!(
            "   fewest misses ({}) -> {} CU · most ({}) -> {} CU · implied {per_miss:.0} CU/miss",
            lo.1, lo.0, hi.1, hi.0
        );
    }

    // This is a finding about the EXISTING public path, not only about M4.
    // `settle_public` is submitted today with no `SetComputeUnitLimit`, so it
    // runs against the 200,000 default. Extrapolating the measured slope, an
    // unlucky-but-legal set of addresses reaches that ceiling and the settlement
    // fails for a reason that has nothing to do with its logic. Recorded in
    // docs/LIMITATIONS.md; not fixed here, because M1–M3 behaviour is frozen for
    // this milestone.
    if max as f64 > DEFAULT_CU_LIMIT as f64 * 0.8 {
        println!(
            "   RISK: {max} CU is within 20% of the {DEFAULT_CU_LIMIT} default limit, \
             and this instruction ships without a compute-budget instruction"
        );
    }

    assert!(
        max - min > 5_000,
        "the spread vanished ({min}..{max}) — if the vaults now carry stored \
         bumps, this test's premise needs rewriting rather than deleting"
    );
    // Deliberately NOT asserted against the 200k default: doing so would make
    // this test flaky for exactly the reason it exists to document.
    assert!(
        min > 0 && max < MAX_CU_LIMIT,
        "settle_public range {min}..{max} CU"
    );
}

/// Build the projected `settle_confidential` instruction: every account the
/// real `settle_public` needs, plus the three proof contexts the confidential
/// cash leg consumes.
fn projected_instruction(d: &Dvp) -> (Instruction, Vec<Pubkey>) {
    let quote = d.quote_key(&QID);

    // Start from the REAL settle_public account list so nothing is forgotten.
    let mut ix = settle_public_ix(
        &d.buyer.pubkey(),
        &quote,
        &d.bond_mint,
        &d.cash_mint,
        &d.buyer_bond,
        &d.seller_cash,
        transfer_extra_accounts(&d.bond_mint, &quote, &d.buyer.pubkey()),
    );

    // The confidential cash leg adds FOUR pre-verified proof contexts: the three
    // standard transfer proofs plus the INV-22 amount binding. All read-only and
    // non-signer — measured, not assumed, in
    // `artifacts/m4-context-replay.json`.
    let contexts = vec![
        Pubkey::new_unique(), // equality (source balance)
        Pubkey::new_unique(), // ciphertext validity
        Pubkey::new_unique(), // range
        Pubkey::new_unique(), // INV-22 amount binding (ciphertext-ciphertext equality)
    ];
    for c in &contexts {
        ix.accounts.push(AccountMeta::new_readonly(*c, false));
    }

    // The confidential transfer's instruction data carries the new decryptable
    // available balance (36 bytes) and the two auditor ciphertexts (64 each).
    // `settle_confidential` must forward them, so they are charged to the
    // instruction data here.
    ix.data.extend_from_slice(&[0u8; 36 + 64 + 64]);

    (ix, contexts)
}

#[test]
fn projected_confidential_settlement_fits_a_legacy_transaction() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");
    let (ix, _) = projected_instruction(&d);

    let payer = d.buyer.pubkey();
    let blockhash = d.env.svm.latest_blockhash();
    let msg = Message::new_with_blockhash(
        &[compute_budget_ix(MAX_CU_LIMIT as u32), ix.clone()],
        Some(&payer),
        &blockhash,
    );
    let vm = VersionedMessage::Legacy(msg);
    let (accounts, writable, signers) = account_stats(&vm);

    // Signature bytes are counted for real: one signer, 64 bytes.
    let buyer = d.buyer.insecure_clone();
    let tx = VersionedTransaction::try_new(vm.clone(), &[&buyer]).expect("sign");
    let size = sizes(&tx);

    println!(
        "LEGACY  size={size}B accounts={accounts} writable={writable} signers={signers} \
         ix_accounts={} ix_data={}B margin={}B",
        ix.accounts.len(),
        ix.data.len(),
        PACKET_LIMIT as i64 - size as i64
    );

    assert!(
        size <= PACKET_LIMIT,
        "projected confidential settlement does NOT fit a legacy transaction: \
         {size}B > {PACKET_LIMIT}B"
    );
}

#[test]
fn projected_confidential_settlement_fits_a_v0_transaction_with_a_lookup_table() {
    let mut d = Dvp::new_hooked();
    d.create_quote(QID).expect("create_quote");
    d.accept_quote(QID).expect("accept_quote");
    let (ix, _) = projected_instruction(&d);
    let quote = d.quote_key(&QID);

    // What belongs in an ALT: everything that is stable across settlements or
    // derivable ahead of time. The proof contexts do NOT — they are freshly
    // created per settlement, and an address must already be in a lookup table
    // before the transaction that uses it.
    let registry = veil_tests::hook::registry_pda(&d.bond_mint);
    let table = AddressLookupTableAccount {
        key: Pubkey::new_unique(),
        addresses: vec![
            veil_tests::dvp::config_pda(),
            d.bond_mint,
            d.cash_mint,
            spl_token_2022_interface::id(),
            eligibility_hook::ID,
            veil_tests::hook::extra_account_meta_list_pda(&d.bond_mint),
            registry,
            veil_tests::hook::participant_pda(&registry, &quote),
            veil_tests::hook::participant_pda(&registry, &d.buyer.pubkey()),
        ],
    };

    let blockhash = d.env.svm.latest_blockhash();
    let msg = v0::Message::try_compile(
        &d.buyer.pubkey(),
        &[compute_budget_ix(MAX_CU_LIMIT as u32), ix.clone()],
        std::slice::from_ref(&table),
        blockhash,
    )
    .expect("compile v0");
    let vm = VersionedMessage::V0(msg);
    let (accounts, writable, signers) = account_stats(&vm);

    let buyer = d.buyer.insecure_clone();
    let tx = VersionedTransaction::try_new(vm.clone(), &[&buyer]).expect("sign");
    let size = sizes(&tx);
    let in_table = vm
        .address_table_lookups()
        .map(|l| {
            l.iter()
                .map(|t| t.writable_indexes.len() + t.readonly_indexes.len())
                .sum::<usize>()
        })
        .unwrap_or(0);

    println!(
        "V0+ALT  size={size}B accounts={accounts} writable={writable} signers={signers} \
         in_lookup_table={in_table} margin={}B",
        PACKET_LIMIT as i64 - size as i64
    );

    assert!(
        size <= PACKET_LIMIT,
        "projected confidential settlement does NOT fit a v0 transaction: {size}B"
    );
    assert!(
        in_table > 0,
        "the lookup table contributed nothing — the addresses were not deduplicated"
    );
}

/// The compute side of the same question, kept separate from the byte side so a
/// failure says which budget was exceeded.
#[test]
fn projected_confidential_settlement_fits_the_compute_budget() {
    let worst = (0..8).map(|_| sample_settlement().0).max().unwrap();

    // Projection, stated as arithmetic rather than as a claim. The public cash
    // `transfer_checked` is NOT subtracted even though the confidential leg
    // replaces it — leaving it in is the conservative direction.
    let projected = worst + CONFIDENTIAL_LEG_CU_VIA_CPI;

    println!(
        "COMPUTE worst-case bond+hook (measured, 8 samples)={worst} \
         + confidential leg (measured via CPI, PDA authority)={CONFIDENTIAL_LEG_CU_VIA_CPI} \
         => projected={projected}"
    );
    println!(
        "   default limit {DEFAULT_CU_LIMIT} · raisable to {MAX_CU_LIMIT} · \
         headroom at the ceiling = {}",
        MAX_CU_LIMIT - projected
    );

    assert!(
        projected < MAX_CU_LIMIT,
        "projected {projected} CU exceeds the raisable ceiling"
    );

    // The conclusion that actually matters for Phase C: the worst case is close
    // enough to the 200k default that a settlement must not rely on it. An
    // explicit `SetComputeUnitLimit` is required, not optional.
    let margin_at_default = DEFAULT_CU_LIMIT as i64 - projected as i64;
    println!("   margin against the 200k DEFAULT = {margin_at_default} CU");
    assert!(
        margin_at_default < 100_000,
        "if the default limit had this much room to spare, the compute-budget \
         instruction could be dropped — re-derive the conclusion"
    );
}

/// A confidential settlement MUST carry an explicit `SetComputeUnitLimit`.
///
/// The worst measured `settle_public` alone has reached 176,382 CU. Adding the
/// measured confidential leg puts the projection within a few tens of thousands
/// of the 200,000 default — close enough that relying on the default would make
/// settlement fail intermittently for reasons unrelated to its logic.
#[test]
fn a_compute_budget_instruction_is_required_not_optional() {
    let worst = (0..8).map(|_| sample_settlement().0).max().unwrap();
    let projected = worst + CONFIDENTIAL_LEG_CU_VIA_CPI;
    println!("worst projected = {projected} CU vs {DEFAULT_CU_LIMIT} default");
    assert!(
        projected as f64 > DEFAULT_CU_LIMIT as f64 * 0.5,
        "projected {projected} CU is comfortably under half the default limit; \
         the 'compute budget instruction is mandatory' conclusion no longer follows"
    );
    // And the byte cost of that instruction is already counted: every layout
    // measurement in this file includes it.
}
