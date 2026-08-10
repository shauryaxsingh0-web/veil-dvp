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

**Educational devnet prototype for a Solana Hacker House London application.
Deadline 2026-08-31. Unaudited. Mock assets only. Never mainnet.**

**Current milestone: M4 — confidential settlement.** M0–M3 complete (see
`docs/ROADMAP.md`). **104 tests passing**, fmt and clippy clean, verified against
a fully clean SBF rebuild. Known gaps: `docs/LIMITATIONS.md`.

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

```bash
anchor build                      # compile both programs + generate IDLs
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

Most Solana tutorials predating ~April 2026 will not compile against this stack.
Read generated templates and crate sources instead.

---

## Security invariants

Twenty-one, `INV-01`…`INV-21`, in `docs/SECURITY_INVARIANTS.md`. **An invariant
without a passing test is not implemented** — do not mark one `✅ Enforced`
until a test has been executed and observed to pass.

The six that shape most design decisions:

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
