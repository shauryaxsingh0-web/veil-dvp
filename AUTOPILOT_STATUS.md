# Veil DvP — Persistent Status

**Continuation instruction: `Continue Veil release preparation`**

If context was compacted or this is a new session, read in this order:

1. this file
2. `CLAUDE.md`
3. `README.md`
4. `docs/LIMITATIONS.md`, `docs/SECURITY_INVARIANTS.md`, `docs/PRIVACY_MODEL.md`
5. `git log --oneline -15` and `git status --short --branch`

Then continue from **§7 Next action** without asking the user to restate the
mission.

> **This file is a status record, not a history.** Where an earlier revision said
> something that is no longer true, it has been **rewritten**, not annotated.
> Corrections that cost real time to discover live in `CLAUDE.md`'s version-trap
> table and in `docs/LIMITATIONS.md`, which are the durable homes for them.

---

## 1. Where the repository actually is

| | |
|---|---|
| Branch | `main` |
| Git remotes | **none** — pushing is impossible as it stands |
| Public-cluster deployment | **none, ever** |
| Milestones | M0–M4 complete; frontend complete |
| Overall | **pre-deployment release candidate** |

**100% is reserved for a public-cluster deployment plus an externally
reproducible live demonstration. Neither has happened. Do not describe this
project as complete, production-safe, audited, legally compliant, or
institution-ready.**

---

## 2. What is verified, and how strongly

Everything in this section was **executed and observed** in the release run of
2026-08-12. Nothing here is quoted from a document.

### The gates

| Gate | Result |
|---|---|
| `bash scripts/verify.sh` | **PASS — 17 checks** |
| `bash scripts/verify.sh --full` | **PASS — 21 checks**, including a real settlement |
| `cd apps/web && npm run verify` | **PASS** — prettier, eslint, tsc, 75 tests, `next build` |

### The counts

| Thing | Count |
|---|---|
| Rust workspace tests | **188**, 0 failed |
| Confidential-balance verifier tests (out of workspace) | **17** |
| Frontend tests / suites | **75 / 9** |
| Integrated settlement claims | **20 / 20** |
| Security invariants | **22**: 18 enforced, 3 partial, 1 blocked on deployment |
| Public product destinations | **5** |

### The measurements

From `artifacts/m4-integrated-settlement.json`. CU figures are **ranges over runs
of identical code** — the `find_program_address` bump-miss effect. **Never quote
the low end.**

| Quantity | Value |
|---|---|
| `settle_confidential` | **977 B**, 21 accounts, 7 writable, **115,243–197,741 CU** |
| `create_quote_confidential` (hook fires) | 752 B, 15 accounts, 83,459–140,459 CU |
| `prepare_confidential_escrow` | 570 B, 11 accounts, 48,177–52,677 CU |
| `withdraw_confidential_escrow` | **526 B**, 11 accounts, 26,384–30,884 CU |
| Range-proof context verification | **1,205 B**, 200,000 CU — must be its own tx |
| Proof-context rent, recovered | 31,208,640 lamports |
| Vault + quote rent, recovered | 9,187,200 lamports |

Worst observed `settle_confidential` is **2,259 CU under** the 200,000 default,
so the explicit `SetComputeUnitLimit` is load-bearing, not cosmetic.

### The two claims worth defending

**INV-22 is ENFORCED.** Three underpayment attacks run against the real deployed
program on the same live quote that then settles correctly, and all three are
rejected with balances and ciphertexts unchanged, each naming its own binding
failure. Attack 1 matters most: every individual proof verifies and the ZK
program accepts all four contexts — it is the quote's immutable commitment that
refuses it.

**The lifecycle TERMINATES.** `withdraw_confidential_escrow` recovers the buyer's
residual, empties the balance ciphertext and leaves the vault closable; both
vaults and the quote then close and all rent is recovered.

---

## 3. What is NOT done — stated plainly

1. **No public-cluster deployment.** Every validator is local and isolated.
   Token-2022 is *read* from devnet at genesis; no transaction is ever sent to a
   public cluster.
2. **No browser proof generation.** The local-validator adapter is deliberately
   inert and reports `unavailable` with the reason. Wiring it needs
   `solana-zk-sdk 7.0.1` compiled to WebAssembly, because the 4.0.0 family the
   programs pin cannot produce proofs the ZK program accepts.
3. **Discovery is demo-only by design.** The settlement programs have no listing
   model. A real adapter would need a separate off-chain service. **Do not invent
   an on-chain marketplace to make the frontend look real.**
4. **A stalled buyer leaves the quote account open.** `withdraw_confidential_escrow`
   needs proofs only the buyer can produce. There is no permissionless crank and
   there cannot be one — `docs/TERMINAL_ROUTES.md` §4.
5. **A buyer who loses their confidential keys cannot recover the residual.**
   Unmitigated by design.
6. **No audit.** The secret scan is a control against accidents, not a review.
   `cargo audit` / `cargo deny` have not been run.
7. **Three invariants remain partial** (INV-03, 08, 11) and one is blocked on a
   deployment that has not happened (INV-15). Reasons in
   `docs/SECURITY_INVARIANTS.md`.

---

## 4. The traps that will otherwise cost a debugging cycle each

The full list is `CLAUDE.md`'s version-trap table. These four are the ones a new
session hits first:

1. **Proof generation must use `solana-zk-sdk 7.0.1`, never 4.0.0.** The
   Fiat–Shamir transcript changed; a 4.0.0 proof is rejected outright. `tests/`
   depends on both, the current one renamed `zk`.
2. **Proof-context authority must be the BUYER, not the vault PDA.** With the PDA
   the range-proof verification serialises to 1,237 B — five over the limit.
3. **Never build sbpf v3 into `target/deploy/`.** LiteSVM 0.10 rejects v3 and the
   workspace suite collapses from 188 passing to about 14. Use
   `--sbf-out-dir target/deploy-v3`, and deploy with the canonical
   `target/deploy/<program>-keypair.json` — `--sbf-out-dir` mints decoy keypairs
   that do not match `declare_id!`.
4. **`--full` needs the public devnet RPC** to clone Token-2022 at genesis, and
   that RPC intermittently times out. The script retries three times and then
   fails loudly. **An environmental failure must never be reported as a protocol
   failure, and must never be made green by relaxing the gate.**

---

## 5. Completed checkpoints

| Commit | What landed |
|---|---|
| `b6db861` | **INV-22 exact payment binding implemented** |
| `aff8891` | The real programs deploy and load as sbpf v3 |
| `1706505` | Encoding parity for all five instructions Veil builds itself |
| `9e67c49` | Fix: `create_quote_confidential` never escrowed the bond |
| `342379d` | **`prepare_confidential_escrow`** — the missing link |
| `6dd6a3c` | **A REAL confidential settlement executes end to end** |
| `0b19e1d` | **INV-22 ENFORCED — three attacks rejected on chain** |
| `dab155b` | **`withdraw_confidential_escrow` — the lifecycle terminates** |
| `592309e` | Terminal-route audit, and the `reclaim_escrow` defect it found |
| `d8f43af` | Confidential adversarial suite + property tests |
| `c5cc871` | One-command verification, secret scan, storage report |
| `2380ced` | Frontend: design system, app shell, typed adapter boundary |
| `d203644` | Frontend: the five product routes, in plain language |
| `6ab4320` | Frontend: 36 tests across 4 suites |
| `0e61361` | Frontend: accessibility and responsive polish |
| `6f60a0a` | Frontend: discovery, 5-destination nav, real dashboard |
| `290aca7` | Frontend: **68 tests**, including both required journeys |
| `1a4ce3c` | `chore: keep .claude out of git entirely` |

Everything from `1a4ce3c` onward belongs to the release-preparation pass and is
recorded in §6.

---

## 6. Release preparation — phase log

| Phase | State |
|---|---|
| A · Correct the source of truth | see below |
| B · Real wallet and adapter boundary | see below |
| C · Local-validator integration and confidential proofs | see below |
| D · Founder documentation | see below |
| E · Release-candidate audit | see below |
| F · GitHub preparation (no push without explicit approval) | see below |

### Phase A — complete

Reconciled every document that contradicted the implementation, rather than
layering corrections under stale text:

- `README.md` **rewritten** for the current state. It described a pre-M4
  milestone and marked M4–M6 incomplete.
- `CLAUDE.md` — said 166 tests (now 188), 14/14 claims (now 20/20), and that the
  confidential residual could not be withdrawn and the lifecycle could not
  terminate. All three were wrong; `withdraw_confidential_escrow` solved it.
- `AUTOPILOT_STATUS.md` — this file. Said `apps/web` was untracked and unfinished.
- `docs/SECURITY_INVARIANTS.md` — said 21 invariants and INV-12 not started.
  **INV-22 added**; INV-12 and INV-10 raised to enforced on the strength of
  tests that now exist; traceability matrix rewritten.
- `docs/LIMITATIONS.md` — removed obsolete claims, kept the closed ones visibly
  struck through so the history is not lost.
- `docs/MASTER_SPEC.md`, `docs/ARCHITECTURE.md`, `docs/REPRODUCIBILITY.md`
  amended in place with dated amendments.
- `LICENSE` **created** — the README had claimed MIT with no licence file.

Two real defects fixed, both of which made things look better than they were:

1. **`scripts/verify.sh` read the committed artifact even when the settlement run
   had failed**, printing "all 20 claims hold" under a red step. It now refuses
   to consult the artifact unless the run completed, and asserts the artifact was
   written by *that* run.
2. **The INV-12 enforcement block in `settle_confidential.rs` was tagged
   `// INV-21`** — a copy error that made `rg "INV-12" programs/` find nothing and
   wrongly suggest the invariant was unenforced.

Also added: `scripts/capture-screenshots.sh` and ten real screenshots, captured
headlessly from the running application and refused if a page does not render its
expected marker.

---

## 7. Next action

**Release preparation is complete and awaiting approval to publish.**

Done this pass, on top of `32ccbb2`:

| Commit | What landed |
|---|---|
| `9e286d7` | Founder documentation — layman, walkthrough, live demo script |
| `e97aa72` | Release audit; fixed a mobile navigation defect; counts reconciled |
| `cf314b5` | `docs/RELEASE_CHECKLIST.md`; removed the placeholder repository URL |

**The only thing left is publication, and it is blocked on four decisions
that are the user's alone:** repository name, visibility, the exact commit,
and whether to tag a release. See `docs/RELEASE_CHECKLIST.md` §6.

Deliberately NOT done, because the release scope excludes them
(`be1e280`): wallet connection and browser proof generation. Do not
reintroduce either, and do not reintroduce marketplace discovery.

### The one defect worth remembering from the audit

The header overflowed 94px at 375px and pushed the Menu button off-screen,
because `.topbar__create--desktop { display: none }` lost to a later
`.btn { display: inline-flex }` — equal specificity, source order wins.
The same trap had already been hit and fixed once for `.nav__toggle`.
**jsdom does no layout, so no rendering test in this suite could ever have
caught it**; `apps/web/test/responsive.test.ts` guards the stylesheet
instead, and was verified by reintroducing the bug.

### Environmental hazard on this machine

The working folder is under `~/Desktop` and appears to be cloud-synced.
The sync creates `" 2"` duplicate files inside `.next/` and `.localnet/`,
and one of them broke `npm run verify` with a TypeScript conflict during
this pass. No tracked file is affected. If a gate fails on a path
containing `" 2"`, delete the build cache rather than debugging the code.

---

## 8. Push and deployment status

- **Nothing pushed. Zero git remotes configured.**
- **No public-cluster deployment.**
- Creating a repository, adding a remote, pushing, releasing or deploying all
  require **explicit approval from the user** on the name, visibility and exact
  commit. Do not do any of them on your own initiative.
