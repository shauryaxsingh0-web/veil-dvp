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

**Phases 2, 3, 4, 4B, 5 and 6 COMPLETE.** Phase 2 was the real integrated confidential
settlement; Phase 3 was proving INV-22 by attack. Both are done.

A confidential delivery-versus-payment now executes end to end against the two
real Veil programs on an isolated validator, with **no stand-ins anywhere**: no
LiteSVM, no `m4-cpi-spike` passthrough, no `spl-token` CLI.

```bash
bash scripts/run-m4-integrated-settlement.sh
```

**INV-22 is ENFORCED**: three underpayment attacks run against the real deployed
program, on the same live quote that then settles correctly, and all three are
rejected with balances unchanged and each naming its own binding failure.

**The lifecycle now TERMINATES.** `withdraw_confidential_escrow` recovers the
buyer's residual, empties the balance ciphertext, and leaves the vault closable;
both vaults and the quote then close and all rent is recovered. **20/20 claims
hold** on a real validator.

## 3. Current task

**Phase 7: rebuild `apps/web` to an exceptional standard.** This is the largest
remaining piece and is ~30% of the final project. Nothing of it has been started;
`apps/web` is still an untracked Next.js scaffold. See §9.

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
| `8b09138` | Docs: Phase 2 recorded, plus the transcript version trap |
| `0b19e1d` | **Phase 3: INV-22 ENFORCED — three attacks rejected on chain** |
| `00b0592` | Docs: enforcement recorded; CU corrected to a range |
| `fd805c2` | Docs: stale claim count |
| `dab155b` | **Phase 4: `withdraw_confidential_escrow` — lifecycle terminates** |
| `592309e` | **Phase 4B: terminal-route audit + the reclaim defect it found** |
| `d8f43af` | **Phase 5: confidential adversarial suite + property tests** |

## 5. Tests currently passing

- **188** workspace tests, 0 failed (was 141 at the start of this session)
- **17** confidential balance-verifier tests
  (`cargo test --locked --manifest-path tools/m4-balance-verifier/Cargo.toml`)
- `anchor build`: 0 warnings, 0 errors
- fmt + clippy (`-D warnings`) clean across workspace and all three tool crates

Added this session: 5 encoding-parity, 9 confidential-quote, 11 escrow-guard,
12 confidential-lifecycle adversarial, 10 property tests.

One command runs everything: `bash scripts/verify.sh` (17 checks, no validator
needed) or `bash scripts/verify.sh --full` (adds the real settlement).

## 6. Exact measurements obtained

**From the integrated run** (`artifacts/m4-integrated-settlement.json`):

| Quantity | Value |
|---|---|
| `settle_confidential` | **977 B**, 21 accounts, 7 writable, **116,741–197,741 CU** |
| `prepare_confidential_escrow` | 570 B, 11 accounts, **48,177–52,677 CU** |
| `withdraw_confidential_escrow` | **526 B**, 11 accounts, **27,884–30,884 CU** |
| Vault + quote rent recovered | 9,187,200 lamports |
| `create_quote_confidential` (hooked) | 752 B, 15 accounts, 99,959 CU |
| Range-proof context verification | 1,205 B, **200,000 CU** (must be its own tx) |
| Proof-context rent recovered | 10,996,800 lamports |

Two things worth carrying forward:

1. **977 B is exactly what `tests/confidential/layout.rs` projected.** First time
   that projection has been checked against reality.
2. **CU is a RANGE, not a point.** Two runs of identical code gave 197,741 and
   116,741 — the `find_program_address` bump-miss effect already documented for
   `settle_public`. Worst observed is 2,259 under the 200,000 default, so the
   explicit `SetComputeUnitLimit` is load-bearing. Never quote the low end.

Earlier, still valid: split-authority proof 9/9 claims
(`artifacts/m4-split-authority.json`); bare confidential transfer 538 B /
14,708 CU; same by CPI with a PDA authority 606 B / 19,418 CU.

## 7. Known blockers

**None.** No command is currently failing.

Open gaps (not blockers):

1. **A stalled buyer leaves the quote account open.** `withdraw_confidential_escrow`
   needs proofs only the buyer can produce, so a buyer who never withdraws
   strands their own residual *and* leaves the seller's quote rent unrecovered.
   There is no permissionless crank and there cannot be one — see
   `docs/TERMINAL_ROUTES.md` §4. Recorded, not solved.
2. **A buyer who loses their confidential keys cannot recover the residual.**
   Unmitigated by design (`docs/PRIVACY_MODEL.md` §4).
3. `apps/web` is untracked, unfinished, and not yet built to standard.

Closed since the last revision: INV-22 enforcement; residual recovery; terminal
closure; the `reclaim_escrow`-on-a-confidential-vault defect (Phase 4B).

## 8. Files currently being edited

None — tree is clean apart from untracked `apps/`.

## 9. Next implementation action

**Phase 7 — rebuild `apps/web` to an exceptional standard.**

This is the single largest remaining piece and the user weights it at ~30% of
the final project. It has **not been started**: `apps/web` is an untracked
Next.js 16.3 / React 19 scaffold with one 432-line `page.tsx`, a `lib/mock.ts`,
and 242 lines of CSS. TypeScript strict is already on. It is deliberately still
untracked — committing a half-built UI is worse than committing none.

It was NOT started this session on purpose. The quality bar set is
"credible beside Stripe, Linear, Fireblocks, Copper, Bloomberg, Clear Street",
and starting it with a third of a context window would have produced exactly the
template-looking result the brief forbids. It needs a full session.

### Build it in this order

1. **Design system first, screens second.** `app/globals.css` with real tokens:
   colour, a typographic scale, spacing, radius, elevation, focus rings, motion
   (and `prefers-reduced-motion`). Institutional and restrained — no gradients,
   no glassmorphism, no neon. Decide the system before drawing a screen.
2. **Typed domain + adapter boundary, before any UI calls anything.**
   `lib/domain.ts` (Quote, Settlement, Participant, ProofContext — mirroring the
   Rust types and the IDL) and `lib/adapter/{types,demo,localnet,index}.ts`
   behind ONE interface. The demo adapter must be deterministic and every value
   it returns must be visibly labelled demo data in the UI. **No fabricated
   transaction signatures anywhere.** Delete `lib/mock.ts` — it predates this
   boundary and must not leak into the real adapter.
3. **Shell** — nav, network indicator (local/demo/devnet), wallet state, pause
   status, responsive mobile nav.
4. **Screens**, in value order: Dashboard → Settlement workspace (the timeline:
   quote → accept → prepare → proofs → settle → withdraw → close, each step
   marked off-chain/on-chain/public/confidential/awaiting-wallet) → Settlement
   detail (real evidence: sizes, CU, proof-context status, rent) → Quote
   creation → Compliance → Security centre → guided Demo mode.
5. **Then** tests (unit + component + one critical-flow test), `next lint`,
   `tsc --noEmit`, and a clean production `next build`.

### Hard rules for that session

- The confidential **price must never** appear in a public screen, URL, log,
  telemetry event or persisted cache. Only in an explicit local private reveal.
- Never claim "audited". Never claim production-ready.
- Real protocol numbers come from `artifacts/m4-integrated-settlement.json`
  (977 B, the CU ranges, rent figures) — the Security centre and Dashboard
  should read that file rather than hardcode figures.
- WCAG 2.1 AA where practical, keyboard navigation, no layout shift.
- `apps/web/AGENTS.md` says this Next.js version has breaking changes and to
  read `node_modules/next/dist/docs/` before writing code. Do that.

### After Phase 7

Phase 8 (founder documentation + Mermaid diagrams) and Phase 9 (release-candidate
audit). `docs/TERMINAL_ROUTES.md` and `docs/REPRODUCIBILITY.md` already exist and
are current; `README.md` has NOT been refreshed for M4 and still describes an
earlier state.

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
bash scripts/verify.sh --full
```

20 checks and 20/20 settlement claims. That is the regression every later phase
must keep green. Without `--full` it is 17 checks and needs no validator.

## 11. Push and deployment status

- **Nothing pushed.** The repository has **0 git remotes configured**; pushing is
  impossible as it stands.
- **No public cluster deployment.** Every validator used is local, isolated, on
  its own ports and ledger, started and stopped by its own script. Token-2022 is
  *read* from devnet at genesis via `--clone-upgradeable-program`; no transaction
  is ever sent to a public cluster.
- **`apps/` untouched**: 0 tracked files, never in any commit, never staged,
  never run. It remains off-limits until the backend completion gate is green.
