# CLAUDE.md — Veil DvP

Context for any future session. Read this first, then `docs/MASTER_SPEC.md`.

---

## What this is

**Veil DvP** — a privacy-aware, compliance-controlled delivery-versus-payment
system for tokenized financial assets on Solana.

> A buyer receives a tokenized bond **if and only if** the seller receives
> payment. Both legs settle atomically, only eligible participants can transact,
> quotes cannot be altered or replayed, and at least the cash amount is
> confidential.

**Educational isolated-local-validator prototype for a Solana Hacker House London application.
Deadline 2026-08-31. Unaudited. Mock assets only. Never mainnet.**

**Current state: M4 complete; pre-deployment release candidate.**
M0–M4 are done. A real confidential delivery-versus-payment executes end to end
against an isolated local validator with **no stand-ins anywhere** — no LiteSVM,
no CPI spike, no `spl-token` CLI. INV-22 is enforced by executed attack and the
confidential lifecycle terminates.

`apps/web` is a clearly labelled simulated settlement walkthrough: **72 tests
across 8 suites**, prettier / eslint / tsc / `next build` all clean. It sends no
Solana transaction.

**Educational isolated-local-validator prototype for a Solana Hacker House London
application. Deadline 2026-08-31. Unaudited. Mock assets only. Never mainnet.**

### Counts, all observed in the release run

| Thing | Count |
|---|---|
| Rust workspace tests | **188** |
| Confidential-balance verifier tests (out of workspace) | **17** |
| Frontend tests / suites | **72 / 8** |
| Integrated settlement claims | **20 / 20** |
| Security invariants | **22** (`INV-01`…`INV-22`) |
| Public product destinations | **5** |
| `scripts/verify.sh` checks | 17 fast · **21** with `--full` |

fmt and clippy clean; `anchor build` emits zero warnings. Known gaps:
`docs/LIMITATIONS.md`.

### Measured, never estimated

From `artifacts/m4-integrated-settlement.json`
(`scripts/run-m4-integrated-settlement.sh`):

| Quantity | Value |
|---|---|
| `settle_confidential` | **977 B**, 21 accounts, 7 writable, **115,243–197,741 CU** |
| `create_quote_confidential` (hook fires) | 752 B, 15 accounts, 83,459–140,459 CU |
| `prepare_confidential_escrow` | 570 B, 11 accounts, 48,177–52,677 CU |
| `withdraw_confidential_escrow` | **526 B**, 11 accounts, 26,384–30,884 CU |
| Range-proof context verification | **1,205 B**, 200,000 CU — must be its own tx |
| Proof-context rent, recovered | 31,208,640 lamports |
| Vault + quote rent, recovered | 9,187,200 lamports |

The CU figures are **ranges over runs of identical code** — the
`find_program_address` bump-miss effect, same as `settle_public`. **Never quote
the low end.** The worst-case 197,741 CU is **2,259 under** the 200,000 default,
so the explicit `SetComputeUnitLimit` is load-bearing.

977 B is exactly what `tests/confidential/layout.rs` projected before the
instruction existed.

**INV-22 is ENFORCED.** Three underpayment attacks run against the real deployed
program on the same live quote that then settles correctly, and all three are
rejected with balances unchanged, each naming its own binding failure
(`docs/INV22_DESIGN.md` §6). Attack 1 is the one that matters: every proof
verifies and the ZK program accepts all four contexts — it is the quote's
immutable commitment that refuses it.

**The lifecycle TERMINATES.** `withdraw_confidential_escrow` recovers the buyer's
residual, empties the balance ciphertext and leaves the vault closable; both
vaults and the quote then close and all rent is recovered. The Phase 4B audit
also found and fixed a real defect: `reclaim_escrow` on a prepared confidential
vault used to fail with a raw Token-2022 error naming neither cause nor remedy,
reachable by an ordinary buyer after an ordinary expiry. It now refuses first
with `ConfidentialBalanceMustBeWithdrawnFirst`.

### The two things that are genuinely not done

1. **No public-cluster deployment.** Every validator is local and isolated.
   Token-2022 is *read* from devnet at genesis; no transaction is ever sent to a
   public cluster. This is why the project is a *pre-deployment* release
   candidate and must never be described as 100% complete.
2. **A stalled buyer leaves the quote account open.** `withdraw_confidential_escrow`
   needs proofs only the buyer can produce. There is no permissionless crank and
   there cannot be one — `docs/TERMINAL_ROUTES.md` §4.

---

## Environment — the two-Solana gotcha

Anchor 1.1.2 manages its own Solana toolchain. Installing it **downgraded the
active release from 4.1.2 to 3.1.10**. Both are installed:

| Purpose | Version | Why |
|---|---|---|
| `anchor build` | Solana **3.1.10**, platform-tools v1.52, rustc **1.89.0** | What Anchor 1.1.2 pins and validates against |
| Local validator | Solana **4.1.2** | Newer runtime; better odds the ZK ElGamal program is enabled |

```bash
agave-install init 3.1.10   # before anchor build
agave-install init 4.1.2    # before running a validator
```

`rust-toolchain.toml` pins the build to rustc 1.89.0 regardless of host stable
(1.97.1).

### PATH

Added to `~/.zshrc`. In a non-login shell, prepend manually:

```bash
export PATH="$HOME/.avm/bin:$HOME/.cargo/bin:$HOME/.local/share/solana/install/active_release/bin:$PATH"
```

---

## Commands

**Start here.** One command, no network, no validator, no wallet — 17 checks:

```bash
bash scripts/verify.sh
```

The same plus a real confidential settlement on an isolated validator — 21
checks, and it asserts the artifact was written by *that* run so a stale
committed file cannot fake a pass:

```bash
bash scripts/verify.sh --full
```

The frontend gate:

```bash
cd apps/web && npm run verify
```

Individual pieces:

```bash
anchor build --ignore-keys        # compile both programs + generate IDLs in a clean clone
```

```bash
cargo test --workspace            # full Rust suite (unit + LiteSVM integration)
```

```bash
cargo test --workspace -- --nocapture   # with program logs
```

```bash
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
```

```bash
anchor keys list                  # program IDs from target/deploy keypairs
```

M4 Phase A evidence — each starts and stops its own isolated validator on its own
ports and ledger, and each fails loudly rather than reporting different numbers:

```bash
bash scripts/run-m4-confidential-lifecycle.sh   # lifecycle + decrypt + classify
```

```bash
bash scripts/run-m4-context-replay.sh           # context survival + replay
```

```bash
bash scripts/run-m4-cpi-spike.sh                # CPI + PDA-authority feasibility
```

Phase 2 — the whole thing, for real. Deploys both programs to an isolated
validator and drives a complete confidential DvP through them:

```bash
bash scripts/run-m4-integrated-settlement.sh
```

The confidential-balance verifier is **outside** the workspace and has its own
lockfile, because it must pin the family `spl-token-cli 5.6.1` uses:

```bash
cargo test --locked --manifest-path tools/m4-balance-verifier/Cargo.toml
```

Regenerate the README screenshots (needs `cd apps/web && npm run dev` running).
It refuses to write a file for a page that did not render its expected marker,
because a screenshot of an error page filed as evidence of a feature is exactly
the failure this project exists to avoid:

```bash
bash scripts/capture-screenshots.sh
```

**Program IDs** (same on localnet and devnet):

- `veil_settlement` — `Bc5EE7Ctgi6xL3y4xTUwaDCBWsBTHKCJmaJx3c2jj6Jd`
- `eligibility_hook` — `Bn2RkCrgNpEQMavpvk8CwXw7NRX4wEgccUtQDJxAYHFV`

Deploy wallet: `.keys/deployer.json` (gitignored, project-local, devnet only).

---

## Architecture in 30 seconds

Two Anchor programs.

**`veil-settlement`** owns the quote lifecycle and settlement.
`Config["config"]` · `Quote["quote", seller, quote_id]` ·
vaults `["vault", quote, mint]`.
`settle_public` emits **both** `transfer_checked` CPIs from **one instruction**,
so Solana's transaction atomicity gives us DvP for free.
Lifecycle: `expire_quote` (status only) · `reclaim_escrow` (funder withdraws) ·
`quarantine_escrow` / `release_quarantine` (compliance deadlock) · `close_quote`.

**`eligibility-hook`** is a Token-2022 transfer hook.
`Registry["registry", mint]` · `Participant["participant", registry, owner]` ·
`ExtraAccountMetaList["extra-account-metas", mint]`.
Token-2022 calls it on every transfer of the bond mint. It can **veto**; it can
never move tokens.

Split by design: **hook on the bond** (who may hold the security),
**confidentiality on the cash** (what price was paid). They never apply to the
same mint, which keeps the two hard features from interacting.

Escrow vaults, not delegates — see `docs/ARCHITECTURE.md` §5.

---

## Coding rules

1. **No floating point** near an amount. `u64` base units, `checked_*` only, via
   `programs/veil-settlement/src/math.rs`.
2. **No `unwrap`/`expect`/`panic!`** on untrusted input in program code. Return a
   typed error from `error.rs`.
3. **Derive, never trust.** Re-derive every PDA in-program and compare. Store the
   canonical bump at init and reuse it (`bump = account.bump`); never accept a
   caller-supplied bump.
4. **Tag the invariant.** Every enforcement site carries `// INV-xx`. Greppable:
   `rg "INV-0" programs/`.
5. **Never claim it works without running it.** Build or test, observe the pass,
   then say so.
6. **No mock masquerading as a feature.** Unimplemented → `NOT IMPLEMENTED` and a
   typed error, never a stub returning `Ok`.
7. **No secrets.** Nothing under `.keys/`, no `.env` values, no ElGamal secrets in
   the browser or in logs.
8. **Quote every path in shell scripts** — the project path contains spaces.

---

## Version traps discovered the hard way

| Trap | Reality |
|---|---|
| `anchor_lang::solana_program::hash` | **Removed in Anchor 1.x.** Use `solana_sha256_hasher::hashv`. |
| Anchor tests are TypeScript/Mocha | **No.** Anchor 1.x scaffolds Rust + LiteSVM. `[scripts] test = "cargo test"`. |
| `@coral-xyz/anchor` is the TS client | **Renamed** to `@anchor-lang/core` at 1.0. |
| `anchor-spl` uses `spl-token-2022` ^11 | **No** — `spl-token-2022-interface` ^2. The heavyweight crate is client/test only. |
| Exact-pinning `solana-*` dev deps | Breaks resolution (litesvm 0.10 needs `solana-keypair` ^3.1). Use caret ranges + committed `Cargo.lock`. |
| "ZK ElGamal proof program is disabled" | Disabled 2025-06. **Do not trust any second-hand claim about re-enablement, including this repo's own earlier notes.** Feature accounts and `executable: true` are BOTH misleading. Only invoking the program is evidence — see `docs/M4_FEASIBILITY.md`. As of 2026-08-10 it **is invocable on devnet**. |
| `#[interface]` for transfer hooks | **Removed in Anchor 1.x.** Use `#[instruction(discriminator = ExecuteInstruction::SPL_DISCRIMINATOR_SLICE)]`. Every tutorial is wrong about this. |
| `Context<'a, 'b, 'c, 'info, T>` | **Anchor 1.1.2 has ONE lifetime**: `Context<'info, T<'info>>`. Needed whenever a handler touches `ctx.remaining_accounts`. |
| `anchor_spl::token_interface::transfer_checked` works with a hook mint | **No.** It builds a fixed 4-account instruction and ignores `remaining_accounts`. Use `programs/veil-settlement/src/token_cpi.rs`. |
| Token-2022 forwards extra accounts blindly to the hook | **No.** v10 resolves the ELAM itself and rejects a mismatch with `AccountResolutionError::IncorrectAccount` (2724315840) *before* calling the hook. |
| `mint_to` triggers the transfer hook | **No.** Only `Transfer`/`TransferChecked` do. |
| LiteSVM runs Ed25519/secp precompiles out of the box | **No.** Needs `litesvm = { features = ["precompiles"] }`, else `InvalidProgramForExecution`. |
| An Ed25519 precompile signer is a transaction signer | **No.** The signature is in instruction data. Check the key *inside* the precompile instruction. |
| `cargo check` catches everything `anchor build` does | **No.** The `#[program]` macro gates (e.g. `init_if_needed` requiring its feature) only fire under `anchor build`. Always build before believing a green check. |
| LiteSVM re-uses a blockhash safely | A byte-identical transaction gets a byte-identical signature and is rejected as `AlreadyProcessed` before reaching the program. `TestEnv::send` advances the blockhash every call. |
| `anchor build` warns about LTO / dual crate types / undefined syscalls | **Not in this repo.** A fully clean SBF rebuild emits zero warnings — see `docs/ROADMAP.md` "Build-warning investigation". |
| `spl-token-cli` derives confidential keys from the token-account address | **No.** It derives from the **`--owner` signer** with a **hardcoded empty public seed** — `derive_confidential_keys(&*owner_signer, b"")`, at `src/command.rs:4193,4866,4952,4994`. The SDK enforces no convention, so it must be read off the writing client. This wrongly-assumed seed cost two failed attempts. |
| `solana-zk-sdk`'s `new_from_signer` is the current KDF | **No.** There was a migration. 4.0.0 used a non-standard `Truncate-128(SHA3-512(..))`; in 7.0.1 those are renamed `*_new_from_signer_legacy` and deprecated, and current derivation is **HKDF-SHA512** via `encryption::derivation::derive_confidential_keys`. Both the KDF *and* the seed had to be right. |
| `solana-zk-sdk 4.0.0` can generate proofs the ZK program accepts | **No — and this is the big one.** The **Fiat–Shamir transcript changed** between 4.0.0 and 7.0.1: 4.0.0 does `Transcript::new(b"<label>")`, 7.0.1 does `Transcript::new(TRANSCRIPT_DOMAIN)` then `append_message(b"dom-sep", b"<label>")`. Different challenges, so a 4.0.0 proof is rejected with `SigmaProof(PubkeyValidity, AlgebraicRelation)`. Proof **generation** must use 7.0.1; the on-chain programs stay on 4.0.0 because they only *read* context accounts. `tests/` depends on both, the second renamed `zk`. |
| The `ProofInstruction` discriminants moved too | **No.** They are variant-for-variant identical across `solana-zk-sdk 4.0.0` and `solana-zk-elgamal-proof-interface 0.1.3` (checked), and the encoding is just `[discriminator] ‖ bytes_of(proof_data)`. That is why `tests/src/bin/integrated.rs` can encode them by hand and keep the two families from meeting at a call site. |
| `transfer_split_proof_data` gives you everything a transfer needs | **Not for INV-22.** It discards `transfer_amount_opening_lo/hi`, and the amount-binding proof needs the *combined* destination opening (`lo + hi·2^16`). Any real Veil client must build the three transfer proofs itself. `tests/src/bin/integrated.rs` does. |
| An Anchor token account is ready for `Reallocate` + `ConfigureAccount` | Only via the **owner**. The cash vault's owner is the quote PDA, so those four Token-2022 instructions have to be program-signed CPIs — that is what `prepare_confidential_escrow` exists for. |
| `cargo build-sbf` output loads on a 4.x validator | **No.** It defaults to `--arch v0`, and Agave 4.1.2 refuses it: *"Detected sbpf_version required by the executable which are not enabled"*. Needs `--arch v3` — and the 3.1.10 platform-tools have no `sbpfv3` target, so it needs the **4.1.2** toolchain. Applies to any future devnet deploy. |
| An ATA is ready for `ConfigureAccount` | **No.** It is created at base size and `ConfigureAccount` returns `InvalidAccountData` until a `Reallocate` adds room for the confidential-transfer extension. The CLI does this silently as its first transaction. |
| A proof context is consumed by the transfer that uses it | **No.** It is passed **read-only, non-signer**, and is byte-identical afterwards. Replay is stopped by the *source state* (`ConfidentialTransferBalanceMismatch`), not by context lifetime. |
| `settle_public` has a fixed compute cost | **No.** 86,413–176,382 CU measured, driven by `find_program_address` bump misses across six PDAs. See `docs/LIMITATIONS.md`. |

Most Solana tutorials predating ~April 2026 will not compile against this stack.
Read generated templates and crate sources instead.

---

## Security invariants

Twenty-two, `INV-01`…`INV-22`, in `docs/SECURITY_INVARIANTS.md`. **An invariant
without a passing test is not implemented** — do not mark one `✅ Enforced`
until a test has been executed and observed to pass.

Eighteen are enforced with adversarial evidence. Three are partial for stated
reasons (INV-03, 08, 11) and one is blocked on a deployment that has not happened
(INV-15). The eight that shape most design decisions:

- **INV-01 Atomicity** — both legs in one instruction.
- **INV-03 Exact terms** — `terms_hash` binds parties, mints, amounts, expiry,
  nonce, program ID and cluster domain.
- **INV-06 Single execution** — status machine + `(seller, quote_id)` PDA seeding.
- **INV-14 No hidden custody** — escrow vaults, never open-ended delegates.
- **INV-16 Non-bypassability** — the policy is on the asset; direct Token-2022
  transfers are gated, and the hook refuses to run outside a real transfer.
- **INV-18 Escrow does not launder eligibility** — vaults are recognised
  structurally as `PDA(["vault", owner, mint], settlement_program)`, and the
  exemption is one-sided: the counterparty must still be approved.
- **INV-19 Safe terminal path** — expiry moves no tokens, so the state machine's
  liveness never depends on the compliance policy.
- **INV-20 Quarantine grants no claim** — the admin cannot choose the
  beneficiary, the destination, or withdraw.
- **INV-22 Exact payment binding** — the confidential amount paid equals the
  amount committed in the signed quote. The three standard proofs establish only
  that a transfer is *well formed*; this is the one that makes the confidential
  leg delivery-versus-payment rather than delivery-versus-something.

---

## Frontend — apps/web

Next.js 16 / React 19, simulated settlement-only walkthrough, 72 tests. One gate:

```bash
cd apps/web && npm run verify
```

Format, lint, typecheck, test, production build. Screenshots are regenerated by
`bash scripts/capture-screenshots.sh` against a running dev server.

Four rules the adapter boundary (`lib/adapter/`) enforces, none of them
stylistic:

1. Every value reaching the UI carries a `source`, and the UI shows it.
2. **The demo adapter never invents a transaction signature.** There is not one
   fake signature in the codebase.
3. **A real adapter never falls back to fixtures.** The local-validator adapter
   returns `unavailable` with the reason.
4. The confidential amount is never in a persistable shape. `revealPayment()` is
   a separate, explicit call.

Discovery is not in the release surface. Dormant files remain temporarily, but
every `/market/**` URL redirects to Create settlement and no visible navigation,
action or search result exposes them. Do not reintroduce a marketplace for this
Hacker House release.

---

## Working agreement

Inspect → plan → one vertical slice → build → test → inspect failures → fix →
document → next milestone.

- Local commits at stable milestones. **Never push without explicit permission.**
- Never deploy to mainnet, buy anything, or expose secrets.
- Ask only when a decision materially changes the product, creates external cost,
  uses credentials, or weakens a security invariant. Otherwise decide, document,
  continue.
- End every milestone with a teaching note: what we built, why, how the
  transaction works, which files matter, which invariant was added, what tests
  passed, what is incomplete, plus five comprehension questions.

**Protect the M1 public-DvP slice above all else.** A polished public DvP with an
honest "dual confidentiality is future work" beats a broken confidential system.
