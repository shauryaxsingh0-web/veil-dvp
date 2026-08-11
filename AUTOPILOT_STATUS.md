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

**Phase 2 — real integrated confidential settlement. COMPLETE.**

A confidential delivery-versus-payment now executes end to end against the two
real Veil programs on an isolated validator, with **no stand-ins anywhere**: no
LiteSVM, no `m4-cpi-spike` passthrough, no `spl-token` CLI. All 11 claims hold.

```bash
bash scripts/run-m4-integrated-settlement.sh
```

Next up is **Phase 3 — the INV-22 attacks**, which is what turns INV-22 from
*implemented* into *enforced*.

## 3. Current task

**Phase 3: execute the underpayment attacks against the real program** and
observe them fail with balances unchanged. See §9.

## 4. Completed checkpoint commits

| Commit | What landed |
|---|---|
| `3d63157` | Encoding parity for the confidential `Transfer` |
| `1a1e075` | Privacy threat model + split-authority model PROVEN |
| `b549ffa` | `settle_confidential` implemented (compiled only) |
| `310413d` | `create_quote_confidential`; blanket gate retired |
| `b9a26db` | INV-22 binding design, verified from pinned crate source |
| `b6db861` | **Phase 1: INV-22 exact payment binding implemented** |
| `901b367` | Corrected a stale status line; re-measured sizes |
| `a9b24c7` | This autopilot control file |
| `aff8891` | Phase 2: the real programs deploy and load as sbpf v3 |
| `1706505` | Encoding parity for **all five** instructions Veil builds itself |
| `9e67c49` | **Fix: `create_quote_confidential` never escrowed the bond** |
| `342379d` | **`prepare_confidential_escrow`** — the missing link |
| `6dd6a3c` | **Phase 2: a REAL confidential settlement executes end to end** |

## 5. Tests currently passing

- **166** workspace tests, 0 failed (was 141 at the start of this phase)
- **17** confidential balance-verifier tests
  (`cargo test --locked --manifest-path tools/m4-balance-verifier/Cargo.toml`)
- `anchor build`: 0 warnings, 0 errors
- fmt + clippy (`-D warnings`) clean across workspace and all three tool crates

New this phase: 5 encoding-parity tests (`confidential/encoding_parity.rs`),
9 confidential-quote tests (`confidential/quote.rs`), 11 escrow-guard tests
(`confidential/escrow_guards.rs`).

## 6. Exact measurements obtained

**From the integrated run** (`artifacts/m4-integrated-settlement.json`):

| Quantity | Value |
|---|---|
| `settle_confidential` | **977 B**, 21 accounts, 7 writable, **197,741 CU** |
| `prepare_confidential_escrow` | 570 B, 11 accounts, **51,177 CU** |
| `create_quote_confidential` (hooked) | 752 B, 15 accounts, 99,959 CU |
| Range-proof context verification | 1,205 B, **200,000 CU** (must be its own tx) |
| Proof-context rent recovered | 10,996,800 lamports |

Two things worth carrying forward:

1. **977 B is exactly what `tests/confidential/layout.rs` projected.** First time
   that projection has been checked against reality.
2. **197,741 CU is 2,259 under the 200,000 default.** The explicit
   `SetComputeUnitLimit` is load-bearing, not precautionary.

Earlier, still valid: split-authority proof 9/9 claims
(`artifacts/m4-split-authority.json`); bare confidential transfer 538 B /
14,708 CU; same by CPI with a PDA authority 606 B / 19,418 CU.

## 7. Known blockers

**None.** No command is currently failing.

Open gaps (not blockers):

1. **INV-22 is implemented and its happy path executes, but is NOT enforced.**
   Enforcement requires the underpayment attack to fail against the real program
   with balances unchanged. That is Phase 3, and the harness now makes it cheap.
2. **The vault's confidential residual cannot be withdrawn.** There is no
   PDA-signed `WithdrawConfidentialTokens`, so after a confidential settlement
   the residual is stranded and `close_quote` cannot run (the token account will
   not close with a non-zero confidential balance). Needs a new instruction.
3. **`cancel_quote` / `reclaim_escrow` on a *prepared* confidential quote** are
   untested and probably broken for the same reason — the cash vault's balance is
   confidential, and those paths move a public `u64`.
4. `apps/` is still untouched and out of scope.

## 8. Files currently being edited

None — tree is clean apart from untracked `apps/`.

## 9. Next implementation action

**Phase 3 — prove INV-22 by attack.** Extend
`tests/src/bin/integrated.rs` with a second quote used purely as a target, and
run at least these, each asserting **balances unchanged**:

1. **Underpayment.** Build the transfer proofs for an amount *below* the price,
   and an amount-binding proof whose `first_ciphertext` encrypts that lesser
   amount under the vault key. Expect `AmountBindingCommitmentMismatch` — the
   binding proof no longer matches `quote.cash_commitment`.
2. **Binding proof about a different transfer.** Supply the *correct* commitment
   but pair it with a validity context from a different (smaller) transfer.
   Expect `AmountBindingTransferMismatch` — this is the check that stops a proof
   that is true but irrelevant.
3. **Wrong destination key.** Binding proof built under a different
   `second_pubkey`. Expect `AmountBindingDestinationKeyMismatch`.

Note while writing these: `build_ciphertext_ciphertext_equality_proof_data`
*refuses to build* when its inputs are inconsistent, so an attacker cannot simply
lie to it — attack 1 has to change the commitment, and attack 2 has to reuse a
context built for another transfer. That constraint is itself worth recording.

Then: the residual-withdrawal instruction (gap 2), which is what makes the
confidential lifecycle terminable.

Three constraints that will otherwise cost a debugging cycle each:

1. **Proof generation must use `solana-zk-sdk 7.0.1`, never 4.0.0.** The
   Fiat–Shamir transcript changed; a 4.0.0 proof is rejected outright. `tests/`
   depends on both, the current one renamed `zk`. See `CLAUDE.md`.
2. **Proof-context authority must be the BUYER, not the vault PDA.** With the PDA
   the range-proof verification serialises to 1,237 B, five over the limit.
3. **Never build sbpf v3 into `target/deploy/`.** LiteSVM 0.10 rejects v3 and the
   workspace suite collapses. Use `--sbf-out-dir target/deploy-v3`, and deploy
   with the canonical `target/deploy/<program>-keypair.json` — `--sbf-out-dir`
   mints decoy keypairs that do not match `declare_id!`.

## 10. Next command to run

```bash
bash scripts/run-m4-integrated-settlement.sh
```

That is the regression the Phase 3 attacks extend. It passes today.

## 11. Push and deployment status

- **Nothing pushed.** The repository has **0 git remotes configured**; pushing is
  impossible as it stands.
- **No public cluster deployment.** Every validator used is local, isolated, on
  its own ports and ledger, started and stopped by its own script. Token-2022 is
  *read* from devnet at genesis via `--clone-upgradeable-program`; no transaction
  is ever sent to a public cluster.
- **`apps/` untouched**: 0 tracked files, never in any commit, never staged,
  never run. It remains off-limits until the backend completion gate is green.
