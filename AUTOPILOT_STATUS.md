# Veil Autopilot — Persistent Status

**Continuation instruction: `Continue Veil Autopilot`**

If context was compacted or this is a new session, read in this order:
1. this file
2. `CLAUDE.md`
3. `docs/INV22_DESIGN.md`, `docs/PRIVACY_MODEL.md`, `docs/SECURITY_INVARIANTS.md`
4. `git log --oneline -12` and `git status --short --branch`

Then continue from **Next implementation action** below without asking the user
to restate the mission.

---

## 1. Starting commit

`b9a26db` — the mission's stated checkpoint. HEAD was already ahead of it with
valid work; that work was kept, not discarded.

## 2. Current phase

**Phase 2 — real integrated confidential settlement.** In progress.

- Phase 1 (exact confidential payment binding): **COMPLETE**
- Phase 2 step 1–3 (v3 build, canonical-keypair deploy, programs load and are
  executable on an isolated validator): **COMPLETE** — `scripts/run-m4-deploy-check.sh`,
  `artifacts/m4-deploy-check.json`
- Phase 2 step 4+ (config init → registry → quote → settlement): **not started**

## 3. Current task

Extend the harness from "programs deployed" to "settlement executed": Veil
config init, eligibility registry + ELAM, approvals, mints, confidential quote,
escrow, accept, vault configuration, four proof contexts, and the real
`settle_confidential` call.

### The open design decision for this step

The harness needs BOTH Anchor instruction encoding for Veil (anchor-lang 1.1.2
family, `solana-zk-sdk 4.0.0`) AND confidential key handling. `tools/m4-context-probe`
lives outside the workspace on the `solana-zk-sdk 7.0.1` family and CANNOT
import `veil-settlement` without a version conflict. Two viable routes:

* **(a) harness inside the workspace** (`veil-tests`), which can import
  `veil-settlement` directly for instruction encoding and use zk-sdk 4.0.0 for
  the buyer's ElGamal keys. Requires Veil to configure the seller's confidential
  account itself rather than via `spl-token` CLI, so no CLI-derived keys are
  involved and no 7.0.1 dependency is needed. `tests/confidential/encoding_parity.rs`
  already proves the 2.1.0 family encodes the confidential transfer identically
  to the family devnet accepted, which is the main risk in this route.
* **(b) split harness**: shell + `spl-token` CLI for setup, a workspace binary
  for Veil instructions, and the existing probe for decryption.

Route (a) is preferred: one crate, one dependency family, no CLI-derivation
coupling. Its one unproven assumption is that 2.1.0 encodes `ConfigureAccount`,
`Deposit` and `ApplyPendingBalance` compatibly — verify that first, the same way
`encoding_parity.rs` verified `Transfer`.

## 4. Completed checkpoint commits

| Commit | What landed |
|---|---|
| `3d63157` | Encoding parity pinned: workspace crate family encodes the confidential `Transfer` byte-identically to the family devnet accepted |
| `1a1e075` | Privacy threat model + **split-authority model PROVEN** on a real validator |
| `b549ffa` | `settle_confidential` implemented (compiles, in IDL) |
| `310413d` | `create_quote_confidential`; blanket `ConfidentialNotImplemented` gate retired |
| `b9a26db` | INV-22 binding design, verified from pinned crate source |
| `b6db861` | **Phase 1: INV-22 exact payment binding implemented** |
| `901b367` | Corrected a stale status line; recorded re-measured sizes |
| `a9b24c7` | This autopilot control file |
| *(pending)* | Phase 2 deploy check — real programs deploy and load as sbpf v3 |

## 5. Tests currently passing

- **141** workspace tests, 0 failed binaries
- **17** confidential balance-verifier tests (`cargo test --locked --manifest-path tools/m4-balance-verifier/Cargo.toml`)
- 17 host-side INV-22 binding tests + 4 `confidential_binding` module unit tests (inside the 141)
- `anchor build`: 0 warnings, 0 errors
- fmt + clippy (`-D warnings`) clean across workspace and all three tool crates

## 6. Exact measurements obtained

**Measured on a real isolated validator** (`artifacts/`):

| Quantity | Value | Source |
|---|---|---|
| Confidential balances decrypted | 600.000000 → 474.750000 / 125.250000, supply 1000.000000 | `m4-run1/2-confidential.json` |
| Bare confidential transfer | 538 B, 8 accounts, 3 writable, 14,708 CU | `m4-context-replay.json` |
| Same via CPI, EOA authority | 574 B, 9 accounts, 19,410 CU | `m4-cpi-spike.json` |
| Same via CPI, **PDA authority** | 606 B, 10 accounts, 19,418 CU | `m4-cpi-spike.json` |
| Proof-context rent | 8,539,920 lamports funded and fully recovered | `m4-context-replay.json` |
| Split-authority proof | 9/9 claims, incl. `0x4 OwnerMismatch` and `0x1a ElGamalPubkeyMismatch` | `m4-split-authority.json` |

**Serialized projection with all four proof contexts** (measured serialization,
projected CU — `tests/confidential/layout.rs`):

| Layout | Size | Accounts | Writable | Signers | Margin to 1,232 B |
|---|---|---|---|---|---|
| legacy | **977 B** | 21 | 7 | 1 | **255 B** |
| v0 + ALT | **734 B** | 21 (9 in table) | 7 | 1 | **498 B** |

Superseded: the old 944 B / 701 B figures (three contexts) and the invalid
"1232 − 538 = 694 B headroom".

CU: `settle_public` measured **86,413–176,382** (a range, driven by
`find_program_address` bump misses across six PDAs); + 19,418 confidential leg
⇒ worst-case projection ≈ 196,000 against the 200,000 default. **An explicit
`SetComputeUnitLimit` is mandatory.** The INV-22 curve-op cost is **not yet
measured** — needs the validator.

## 7. Known blockers

**None.** No command is currently failing.

Resolved since creation: the real Veil programs **do** deploy and load on an
isolated validator as sbpf v3 under their canonical ids
(`artifacts/m4-deploy-check.json`, 0 loader rejections). `solana program show`
needs an explicit `--keypair`, or it looks for the user's default signer at
`~/.config/solana/id.json` — which this project must never depend on or modify.

Open gaps (not blockers):
1. **INV-22 is implemented and host-validated, NOT enforced.** Enforcement
   requires the underpayment attack to fail against the real program on a
   validator with balances unchanged (Phase 3).
2. **The seller's off-chain commitment verification flow does not exist.** The
   commitment is under the *buyer's* vault ElGamal key, so the seller must
   verify it before signing via an `(amount, opening)` reveal. Phase 2 item 10
   depends on building this.
3. `settle_confidential` and `create_quote_confidential` have **never executed**.

## 8. Files currently being edited

None — tree is clean.

## 9. Next implementation action

1. Extend `tests/confidential/encoding_parity.rs` to cover `configure_account`,
   `deposit` and `apply_pending_balance`, confirming the workspace's
   `spl-token-2022-interface 2.1.0` encodes them identically to the 3.0.0 family
   already proven against devnet. Emit the golden vectors from
   `tools/m4-context-probe --bin m4-golden-transfer` (extend it likewise).
2. If parity holds, build the harness as **route (a)**: a workspace binary
   `tests/src/bin/integrated.rs` plus `scripts/run-m4-integrated-settlement.sh`,
   driving the deployed programs over JSON-RPC.
3. Reuse `tools/m4-context-probe/src/bin/split_authority.rs` as the reference for
   the confidential half — it already configures a PDA-owned vault with a
   separate party's ElGamal key by CPI, deposits, applies, builds proof contexts
   and transfers, all proven on a validator.

Three constraints that will otherwise cost a debugging cycle each:

1. **Proof-context authority must be the BUYER, not the vault PDA.** With the
   PDA the range-proof verification serialises to 1,237 B — five bytes over the
   limit — because the PDA is an extra account while the buyer is already the
   fee payer and deduplicates.
2. **`quote.cash_commitment` is encrypted under the BUYER's vault ElGamal key**,
   not the seller's. Forced by `CiphertextCiphertextEqualityProofData::new`
   needing the secret for `first` and the opening for `second`; only the buyer
   holds both.
3. **Never build sbpf v3 into `target/deploy/`.** LiteSVM 0.10 rejects v3 and
   the workspace suite drops from 141 passing to 14. Use
   `--sbf-out-dir target/deploy-v3`, and note that flag mints *new* program
   keypairs that do **not** match `declare_id!` — deploy with the canonical
   `target/deploy/<program>-keypair.json`.

## 10. Next command to run

```bash
bash scripts/run-m4-deploy-check.sh
```

That rebuilds the v3 artifacts, deploys both programs to a fresh isolated
validator and asserts they load — the baseline the next step builds on. It
passes today.

## 11. Push and deployment status

- **Nothing pushed.** The repository has **0 git remotes configured**; pushing
  is impossible as it stands.
- **No public cluster deployment.** Every validator used is local, isolated, on
  its own ports and ledger, started and stopped by its own script. Token-2022 is
  *read* from devnet at genesis via `--clone-upgradeable-program`; no transaction
  is ever sent to a public cluster.
- **`apps/` untouched**: 0 tracked files, never in any commit, never staged,
  never run. It remains off-limits until the backend completion gate is green.
