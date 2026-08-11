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

**Phase 2 — real integrated confidential settlement.** Not started.

Phase 1 (exact confidential payment binding) is **COMPLETE**.

## 3. Current task

Build the isolated real-validator harness that executes the genuine
`settle_confidential` instruction end to end.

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

Build the Phase 2 harness:

- `scripts/run-m4-integrated-settlement.sh`
- `tools/m4-context-probe/src/bin/integrated.rs`

Reuse `tools/m4-context-probe/src/bin/split_authority.rs` — it already performs
the confidential half correctly (configure a PDA-owned vault with the buyer's
ElGamal key by CPI, deposit, apply, build proof contexts, transfer).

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
cargo build-sbf --arch v3 --sbf-out-dir target/deploy-v3 \
  --manifest-path programs/veil-settlement/Cargo.toml
```

(with `PATH` fronted by
`$HOME/.local/share/solana/install/releases/4.1.2/solana-release/bin`)

then deploy against an isolated validator with:

```bash
solana program deploy --program-id target/deploy/veil_settlement-keypair.json \
  target/deploy-v3/veil_settlement.so
```

## 11. Push and deployment status

- **Nothing pushed.** The repository has **0 git remotes configured**; pushing
  is impossible as it stands.
- **No public cluster deployment.** Every validator used is local, isolated, on
  its own ports and ledger, started and stopped by its own script. Token-2022 is
  *read* from devnet at genesis via `--clone-upgradeable-program`; no transaction
  is ever sent to a public cluster.
- **`apps/` untouched**: 0 tracked files, never in any commit, never staged,
  never run. It remains off-limits until the backend completion gate is green.
