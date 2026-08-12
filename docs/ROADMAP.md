# Veil DvP — Roadmap and Risk Register

> Historical build roadmap. The Hacker House release scope is now the
> settlement-only product described in the root README. Marketplace discovery,
> browser wallet/proof generation, authentication, KYC operations and public
> deployment are deliberately deferred; milestone counts below record the path
> taken and are not the current release checklist.

**Deadline:** 2026-08-31 · **Started:** 2026-08-10 · **Working days available:** ~21

**Prime directive:** protect the working public-DvP vertical slice. A polished,
fully tested public DvP with an honest "confidential settlement is future work"
section beats a half-working confidential system that cannot be demonstrated.

---

## Status board

| Milestone | Scope | Status |
|---|---|---|
| **M0** Foundation | Env verified, deps pinned, repo scaffolded, specs written, programs build, test runner works, CI | ✅ **Complete** |
| **M1** Public DvP spine | Mock tokens, quote lifecycle, atomic two-leg settlement, conservation + replay + rollback tests | 🟢 **Core complete** (close_quote + expire_quote outstanding) |
| **M2** Eligibility + lifecycle gate | Token-2022 bond, registry, transfer hook, approve/revoke/expire, substitution tests, full quote lifecycle, quarantine | ✅ **Complete** — 86 tests |
| **M3** Quote integrity | Terms hash, nonce, domain separation, offchain signed RFQ, adversarial tests | ✅ **Complete** — 104 tests |
| **M4** Confidential settlement | Confidential accounts, proofs, confidential cash leg, pending balances, invalid-proof tests | 🟡 **Phase A complete — GO**. Balances decrypted, contexts/replay/CPI measured, layout serialized. Phase B/C not started. 118 tests |
| **M5** Product | Frontend, seed/demo scripts, receipts, attack lab, error handling | ⬜ |
| **M6** Hardening and release | Full suite, fuzz/property tests, dependency + secret review, compute/size measurements, devnet deploy, docs, demo video | ⬜ |

---

## M0 — Foundation ✅

Completed 2026-08-10. Evidence:

- Toolchain installed and version-verified: Rust 1.97.1 host / **1.89.0 build**,
  Solana **3.1.10** build + 4.1.2 available for the validator, Anchor 1.1.2,
  Node 26.4.0, npm 11.17.0.
- Both programs compile: `veil_settlement.so` (161 KB), `eligibility_hook.so` (200 KB).
- IDLs generate for both.
- **17 tests pass**: 14 unit + 3 LiteSVM integration against real bytecode.
- Specs written: `MASTER_SPEC.md`, `ARCHITECTURE.md`, `SECURITY_INVARIANTS.md`,
  this file, `CLAUDE.md`.

Two findings worth carrying forward:

1. Anchor 1.1.2 **took over the Solana toolchain**, downgrading the active
   release 4.1.2 → 3.1.10. Documented rather than fought.
2. Anchor 1.x **removed `anchor_lang::solana_program::hash`**. Any tutorial
   older than ~April 2026 will not compile against this stack.

---

## M1 — Public DvP spine 🟢 core complete

The vertical slice that must survive everything else. **36 tests passing.**

- [x] Mock Token-2022 assets: VBILL (0 dp) and VUSD (6 dp), built in the test harness
- [x] `create_quote` — Quote PDA, terms hash, bond → `bond_vault`
- [x] `accept_quote` — bind buyer, cash → `cash_vault`
- [x] `cancel_quote` — refund and **close** the vault
- [x] `settle_public` — **both `transfer_checked` CPIs in one instruction**
- [x] `QuoteCreated` / `QuoteAccepted` / `SettlementExecuted` / `QuoteCancelled` events
- [x] Tests: happy path, exact final balances, conservation, replay, rollback (both
      orderings), expiry, wrong signer ×3, wrong destination ×2, substituted mint,
      duplicate nonce, double acceptance, lifecycle guards
- [x] `expire_quote` — completed in the M2 lifecycle gate
- [x] `close_quote` — completed in the M2 lifecycle gate

**Exit criterion — met.** A LiteSVM test settles 100 VBILL against 95,000 VUSD,
both balances reconcile exactly, and a forced transaction failure leaves every
account byte-identical.

### Findings

- `settle_public` initially died with `Access violation in stack frame 5`. Cause:
  eight deserialized accounts overflowed the 4 KB BPF stack frame. Fix: `Box`
  every `Account`/`InterfaceAccount` in that instruction.
- The adversarial suite briefly passed **vacuously** — every "must fail" test
  passed only because settlement was broken for an unrelated reason. Positive
  tests are what caught it. Every negative test now has a positive counterpart.

## M2 — Eligibility ✅

Completed 2026-08-10. **62 tests passing** (was 36 at M1); fmt and clippy clean.

- [x] Bond mint created with the real Token-2022 `TransferHook` extension
- [x] `initialize_extra_account_meta_list` — the ELAM recipe at the
      interface-mandated address
- [x] `execute` transfer-hook entrypoint performing real validation
- [x] `set_registry_paused` — added because the hook's `paused` check would
      otherwise have been unreachable dead code
- [x] Registry stores the recognised `settlement_program` (immutable after init)
- [x] Approval, revocation, expiry — all proven through real Token-2022 transfers
- [x] Escrow compatibility without a blanket program whitelist
- [x] M1 atomicity/rollback/replay/expiry re-proven with the hook enabled

### Findings

1. **`anchor_spl::token_interface::transfer_checked` cannot drive a hook-enabled
   mint.** It builds a fixed four-account instruction and ignores
   `remaining_accounts`. Every bond transfer now goes through
   `veil-settlement/src/token_cpi.rs`, which builds the instruction by hand and
   calls `spl_transfer_hook_interface::onchain::add_extra_accounts_for_execute_cpi`.
   This was the only Milestone 1 change M2 required.
2. **Anchor 1.x removed the `#[interface]` macro.** Every transfer-hook tutorial
   still uses it. The 1.1.2 replacement is
   `#[instruction(discriminator = ExecuteInstruction::SPL_DISCRIMINATOR_SLICE)]`.
3. **Anchor 1.1.2's `Context` has one lifetime, not four.** `Context<'info, T<'info>>`,
   not `Context<'a, 'b, 'c, 'info, T<'info>>`.
4. **Token-2022 v10 validates the extra accounts itself**, rejecting a mismatch
   with `AccountResolutionError::IncorrectAccount` (2 724 315 840) *before*
   invoking the hook. The hook's own `check_account_infos` is therefore defence
   in depth on a path not reachable through a normal transfer. Documented rather
   than claimed as independent evidence.
5. `mint_to` does **not** invoke a transfer hook — only `Transfer`/`TransferChecked` do.

### Lifecycle gate (closed before starting M3)

Five instructions completed the quote lifecycle and resolved the compliance
deadlock M2 introduced:

| Instruction | Authority | Purpose |
|---|---|---|
| `expire_quote` | permissionless | Status only, **moves no tokens**, so it always succeeds |
| `reclaim_escrow` | the funder of that vault | Withdraw own escrow, close the vault |
| `quarantine_escrow` | protocol admin | Relocate an escrow compliance will not release, so the quote can close |
| `release_quarantine` | the beneficiary | Withdraw quarantined assets — still hook-gated |
| `close_quote` | seller | Close a terminal quote whose vaults are already closed |

**The deadlock.** A seller who escrows bonds and is then revoked cannot receive
their own refund — the hook correctly refuses it — so the bonds and the quote's
rent would be stranded forever.

**The resolution, and why it is not an administrator backdoor.** Expiry was
split from withdrawal so the state machine's liveness never depends on the
compliance policy. Quarantine then relocates the assets to a PDA derived from
`(mint, beneficiary)` where the beneficiary is **recomputed from the quote**, not
chosen. The administrator cannot pick the beneficiary, cannot pick the
destination, and cannot withdraw. Release requires the beneficiary's signature
and still passes through the transfer hook, so a permanently revoked party never
receives the asset — which is the correct outcome for a restricted security.

### Not done in M2

- Substituted *token program* test (INV-08 stays 🟠).
- Devnet verification: everything so far is LiteSVM with Token-2022 v10.
- Quarantine is only exercised for the bond leg; the cash leg has no hook, so
  its refund cannot deadlock, but the instruction supports it and is untested
  there.

### Build-warning investigation

Requested explicitly, so here is the evidence rather than a dismissal. A fully
clean SBF rebuild (`rm -rf target/sbpf-solana-solana target/deploy/*.so &&
anchor build`) recompiles all 96 units and emits **zero warnings** — no dual
crate-type warning, no LTO warning, no undefined-syscall warning. The only lines
matching `syscall` are the crate *names* `solana-define-syscall`.

There is one real observation behind that name: **three versions of
`solana-define-syscall` (3.0.0, 4.0.1, 5.2.0) coexist** in the graph, pulled in
by different solana-* families. That is duplication, not breakage — each is
compiled into the units that ask for it, and syscall symbols resolve at the SBF
loader level against the runtime, not across crate versions.

Proof the freshly built bytecode executes the affected paths: the artifacts were
rebuilt and the LiteSVM suite, which loads `target/deploy/*.so` directly, passes
86/86 including every token-CPI and transfer-hook path.

---

## M3 — Quote integrity ✅

Completed 2026-08-10. **104 tests passing.**

- [x] `create_quote_signed` — offchain seller-signed RFQ
- [x] Native **Ed25519 precompile** verification (no homemade cryptography)
- [x] Instruction-sysvar introspection, deterministic relative position
- [x] Binds seller, buyer, both mints, both amounts, expiry, nonce, quote
      version, program ID and configured cluster domain
- [x] Rejects missing, reordered, malformed and unrelated verification
      instructions
- [x] 16 adversarial tests + 2 controls
- [x] `create_quote` preserved and **labelled** as the manual/demo path

### The attack this milestone is really about

An Ed25519 precompile instruction can name a *different* instruction as the
source of its public key, signature or message. A program that naively reads the
bytes at `message_data_offset` would conclude something was signed that never
was. `rfq.rs` requires all three `*_instruction_index` fields to be `u16::MAX`
(self-contained) and pins the canonical offsets. Tested by
`a_signature_referencing_another_instruction_fails`.

### Findings

- **LiteSVM gates precompiles behind a cargo feature.** Without
  `features = ["precompiles"]` any transaction containing an Ed25519 instruction
  fails with `InvalidProgramForExecution` and the program never runs.
- A precompile signer is **not** a transaction signer — the signature lives in
  instruction data. That is precisely why the program must check *whose* key is
  in the precompile instruction rather than trusting the transaction's signers.

### Honest limitation

The seller must still sign the transaction, because escrowing the bond moves
their own tokens. See `docs/LIMITATIONS.md`.

---

## M4 — Confidential settlement 🟡

Highest-uncertainty milestone. Timeboxed — see R2/R3.

### Phase A — feasibility ✅ **complete, GO** (2026-08-11)

Full account in `docs/M4_FEASIBILITY.md` rev 5. Everything below was measured,
not estimated; every figure has an artifact under `artifacts/`.

- [x] ZK ElGamal availability confirmed by **invoking** the program
- [x] Confidential-transfer VUSD mint, configured accounts, deposit, apply, transfer
- [x] Whole lifecycle executed twice on clean, scoped local state — 19 transactions each
- [x] **Confidential balances independently DECRYPTED**: 600.000000 / 474.750000 /
      125.250000, supply 1000.000000, reconciled and cross-checked AES vs ElGamal.
      Root cause of the previous blocker: `spl-token-cli 5.6.1` derives from the
      `--owner` signer with a **hardcoded empty public seed**, not the
      token-account address.
- [x] Proof-context lifecycle: create → verify → **survive** → use → close, rent
      fully recovered (8,539,920 lamports funded and reclaimed)
- [x] Final transfer **constructed independently** of the CLI and accepted
- [x] Replay rejected **before** closure (`ConfidentialTransferBalanceMismatch`)
      and **after** (`IncorrectProgramId`); no balance moved either time
- [x] **CPI works, including with a program-signed PDA as source authority** —
      no delegate required, INV-14 untouched
- [x] Realistic Veil settlement **serialized**: 944 B legacy / 701 B v0+ALT
      against the 1,232 B cap; compute measured as a range, not a point
- [x] Automated gates: 118 workspace tests + 17 in the isolated verifier

### Phase B — privacy threat model ⬜ not started

- [ ] What an observer, an auditor and the counterparty can infer from amounts,
      timing and the public bond leg
- [ ] **Custody of the vault's ElGamal/AES keys** — the open design question. A
      PDA has no secret key and cannot derive confidential keys from a signature.

### Phase C — implementation ⬜ not started

- [ ] `settle_confidential`
- [ ] Client-side proof generation and context preparation in the app
- [ ] Explicit `SetComputeUnitLimit` on settlement (mandatory — see LIMITATIONS)
- [ ] Address lookup table for the nine stable settlement accounts
- [ ] Tests: invalid proof, proof for a different recipient, stale context account

**Scope-reduction ladder** if blocked, in order:
1. Confidential cash leg atomic with public bond leg. ← target
2. Confidential cash leg, bond leg atomic where size permits; document the constraint.
3. Confidential transfer demonstrated standalone, DvP stays public; document honestly.

Never: fake it, or sacrifice M1.

---

## M5 — Product ⬜

Screens: overview · role selector · registry · create quote · review/accept ·
settlement preview · execute · receipt · quote history · **attack lab** ·
architecture and security explainer.

The attack lab is the differentiator. Anyone can demo a happy path; a live panel
of deliberately rejected attacks with the actual program error codes is what
makes a reviewer believe the invariants are real.

---

## M6 — Hardening and release ⬜

- [ ] Property/fuzz tests: conservation, single settlement, account substitution
- [ ] Compute-unit and transaction-size measurements table
- [ ] Dependency audit (`cargo audit`, `npm audit`) and secret scan
- [ ] Devnet deployment + `docs/DEPLOYMENT.md` with program IDs and upgrade authority
- [ ] `docs/LIMITATIONS.md`
- [ ] Two-minute demo video outline
- [ ] Hacker House application description

---

## Risk register

Severity × likelihood. Reviewed at every milestone boundary.

| ID | Risk | Sev | Lik | Mitigation | Status |
|---|---|---|---|---|---|
| **R1** | Project path contains spaces (`PROJECTS /Veil DvP`), which breaks some Solana tooling | High | Med | **Tested at M0: `anchor build` and `cargo test` both work.** Watch for it in shell scripts — quote every path. | ✅ Retired |
| **R2** | ZK ElGamal proof program unavailable on the chosen test cluster | High | Med | **Resolved 2026-08-10 by invocation probe**: live on devnet and in LiteSVM. The earlier "re-enabled per GitHub issue" claim was unverified and is corrected in `docs/M4_FEASIBILITY.md`. | ✅ Retired |
| **R3** | Two confidential legs exceed transaction size / compute limits | Med | **High** | **Measured 2026-08-11.** The target rung — public bond + confidential cash — fits: 944 B legacy, 701 B with an ALT, against 1,232 B. Compute is a range (86k–176k for the bond leg alone) and needs an explicit `SetComputeUnitLimit`. Two *confidential* legs remain untested and out of scope. | 🟢 Mitigated for the target rung |
| **R4** | Anchor 1.x is young; sparse documentation and examples, most tutorials target 0.30/0.31 | Med | High | Read the generated template and crate sources rather than blogs. Already burned us once (`solana_program::hash`). | 🟡 Open |
| **R5** | Transfer hook interacts badly with confidential transfers on the same trade | Med | Med | Deliberate design split: hook on the bond, confidentiality on the cash. They never apply to the same mint. | 🟢 Mitigated by design |
| **R6** | Scope creep sinks the deadline | High | Med | Milestone gates. M1 is protected. Confidentiality has a three-rung scope-reduction ladder. | 🟡 Open |
| **R7** | Devnet instability or airdrop rate limits during the demo | Med | Med | Demo must run on localnet too. Seed script idempotent and re-runnable. Record a video as backup. | 🟡 Open |
| **R8** | Secret leakage — keypairs or ElGamal keys committed or shown in the browser | **High** | Low | `.keys/` gitignored and verified at M0. Secret scan in CI. ElGamal keys never leave a server-side/local context. | 🟡 Open |
| **R9** | `init_if_needed` re-initialisation attack in the hook | High | Low | Used in exactly one instruction, admin-gated, and the handler treats an existing record as an update rather than a fresh init. Covered by an adversarial test in M2. | 🟡 Open |
| **R10** | Disk exhaustion — 33 GB free at start, Rust/Solana toolchains and target dirs are large | Low | Med | Monitor. `cargo clean` between milestones if needed. | 🟡 Open |

---

## Working agreement

1. Inspect → plan → one vertical slice → build → test → inspect failures → fix →
   document → next.
2. Nothing is claimed to work until a build or test has been **executed and observed**.
3. Mocks are labelled. Unimplemented is labelled `NOT IMPLEMENTED`, never stubbed
   to return success.
4. Every milestone ends with a teaching note and a five-question comprehension check.
5. Local commits at stable milestones. **No pushing without explicit permission.**
