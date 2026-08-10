# Veil DvP — Security Invariants

These fifteen invariants are **acceptance conditions**, not aspirations.

Rules of engagement:

1. Every invariant has an ID, `INV-01` … `INV-15`.
2. Every invariant names the code that enforces it and the test that proves it.
3. **An invariant with no passing test is not implemented.** The status column may not read
   `✅ Enforced` until a test has been executed and observed to pass.
4. Program code that enforces an invariant carries a comment `// INV-xx` at the check site, so the
   mapping is greppable: `rg "INV-0" programs/`.

**Status legend:** `⬜ Not started` · `🟠 Partial (a component is proven, the invariant is not)` ·
`🟡 Code written, untested` · `✅ Enforced (test passing)`

`🟠 Partial` is used deliberately and often. A passing unit test for a hash
function does **not** mean quote terms are enforced — it means the hash is
injective. The invariant is only `✅` when an end-to-end test shows the *attack*
failing against the real program.

**Last verified:** 2026-08-10, M1. `cargo test --workspace` → **36 passed, 0 failed**.
`cargo fmt --check` and `cargo clippy -D warnings` both clean.

---

## INV-01 — Atomicity

> The bond cannot move without payment, and payment cannot move without the bond.

**Mechanism.** Both `transfer_checked` CPIs are emitted from a **single instruction** in
`settle_public`. Solana commits a transaction all-or-nothing: if any instruction returns `Err`,
every account mutation in the transaction is discarded by the runtime. There is no window in
which one leg has landed and the other has not.

**Enforced in:** `programs/veil-settlement/src/instructions/settle_public.rs`
**Proven by:** `tests/adversarial/atomicity.rs` — force the second leg to fail (insufficient cash)
and assert *both* balances are byte-identical to their pre-transaction values.

**Status:** ⬜ Not started

---

## INV-02 — Conservation

> Settlement creates and destroys nothing. Units in = units out.

**Mechanism.** The program only ever calls `transfer_checked`. It never calls `mint_to` or `burn`,
and it holds no mint authority over either asset.

**Enforced in:** `programs/veil-settlement/src/instructions/*.rs` (absence of mint/burn CPI)
**Proven by:** `tests/integration/conservation.rs` — assert
`Σ bond_balances_before == Σ bond_balances_after` and the same for cash, across every settlement
path, including the vaults.

**Status:** ⬜ Not started

---

## INV-03 — Exact terms

> Executed assets, quantities and parties match the accepted quote exactly.

**Mechanism.** `terms_hash` binds seller, buyer, both mints, both amounts, expiry, nonce,
settlement mode, program ID and cluster genesis hash. Every settle path recomputes the hash from
the accounts actually supplied and rejects on mismatch.

**Enforced in:** `programs/veil-settlement/src/state/quote.rs::compute_terms_hash`,
called from every settle instruction.
**Proven by:** `tests/adversarial/terms_binding.rs` — one test per bound field, each mutating a
single field and asserting `ErrorCode::TermsHashMismatch`.

**Status:** ⬜ Not started

---

## INV-04 — Authorization

> Only the correct authority may create, accept, cancel or settle.

**Mechanism.** Anchor `has_one` / explicit `require_keys_eq!` against the `Quote` fields, plus
`Signer` constraints. Seller cancels; buyer accepts and settles; admin manages eligibility.

**Enforced in:** account structs in `programs/veil-settlement/src/instructions/*.rs`
**Proven by:** `tests/adversarial/authorization.rs` — wrong signer for each of the four
operations.

**Status:** ⬜ Not started

---

## INV-05 — Eligibility

> Ineligible, revoked or expired participants cannot receive or send restricted assets.

**Mechanism.** Token-2022 transfer hook. The bond mint carries the `TransferHook` extension
pointing at `eligibility-hook`; the token program CPIs into it on every transfer, and a returned
error fails the whole transfer.

**Enforced in:** `programs/eligibility-hook/src/lib.rs::execute`
**Proven by:** `tests/adversarial/eligibility.rs` — revoked buyer, expired buyer, never-approved
buyer, revoked seller; all must fail with balances unchanged.

**Status:** ⬜ Not started

---

## INV-06 — Single execution

> A quote settles at most once.

**Mechanism.** Status machine. `settle_*` requires `status == Accepted` and sets `status =
Settled` before returning. A replayed transaction finds `Settled` and fails. Additionally the
vaults are empty after settlement, so even a status bug cannot move value twice.

**Enforced in:** `programs/veil-settlement/src/instructions/settle_public.rs` (status guard)
**Proven by:** `tests/adversarial/replay.rs` — settle, then resubmit the identical instruction;
assert `ErrorCode::InvalidQuoteStatus` and unchanged balances.

**Status:** ⬜ Not started

---

## INV-07 — Expiry

> An expired quote cannot settle.

**Mechanism.** `require!(clock.unix_timestamp < quote.expiry, ErrorCode::QuoteExpired)` in every
settle path. Expiry is exclusive: `now == expiry` is already expired.

**Enforced in:** every settle instruction.
**Proven by:** `tests/adversarial/expiry.rs` — warp the test clock past expiry, attempt settle.

**Status:** ⬜ Not started

---

## INV-08 — No substitution

> Fake mints, token programs, token accounts, hooks or proof accounts must fail.

**Mechanism.** Four layers:
1. `terms_hash` covers both mint addresses (INV-03).
2. Anchor `token::mint = ...`, `token::authority = ...` constraints on every token account.
3. `token_program` is constrained to the Token-2022 program ID — a substituted token program
   fails the address check, not merely a signature check.
4. Vault addresses are PDAs derived from the quote; a supplied vault that is not the derived
   address fails.

**Enforced in:** account structs; `programs/veil-settlement/src/constants.rs`
**Proven by:** `tests/adversarial/substitution.rs` — attacker mint, attacker vault, legacy
SPL-Token program, mismatched ATA.

**Status:** ⬜ Not started

---

## INV-09 — No arbitrary destination

> Assets cannot be redirected to attacker-controlled accounts.

**Mechanism.** Destination token accounts are not free parameters: the bond destination must be
the ATA of `quote.buyer` for `quote.bond_mint`, and the cash destination the ATA of `quote.seller`
for `quote.cash_mint`. Both are derived in-program and compared.

**Enforced in:** `settle_public` / `settle_confidential_cash` account structs.
**Proven by:** `tests/adversarial/destination.rs` — pass an attacker ATA as bond destination.

**Status:** ⬜ Not started

---

## INV-10 — Safe arithmetic

> All arithmetic is checked, with deliberate rounding.

**Mechanism.** `overflow-checks = true` in the release profile, plus explicit
`checked_add`/`checked_sub`/`checked_mul` returning `ErrorCode::MathOverflow`. No floats, no `as`
casts that can truncate a financial amount.

**Enforced in:** `programs/veil-settlement/src/math.rs`, `Cargo.toml` release profile.
**Proven by:** `tests/unit/math.rs` including `u64::MAX` boundary cases, plus a proptest that
`checked_*` never wraps.

**Status:** ⬜ Not started

---

## INV-11 — PDA integrity

> Seeds, bumps, ownership and data types are validated.

**Mechanism.** Canonical bumps are stored at init and thereafter passed to `seeds::bump = ...`,
never recomputed from user input. Anchor's `#[account]` discriminator prevents type confusion.
Owner checks are implicit in Anchor's `Account<'info, T>` but asserted explicitly for any account
read via `AccountInfo`.

**Enforced in:** all account structs.
**Proven by:** `tests/adversarial/pda_integrity.rs` — non-canonical bump, wrong seeds, account of
the correct size but wrong discriminator.

**Status:** ⬜ Not started

---

## INV-12 — Proof binding

> Confidential proof data must correspond to the intended source, destination and transfer.

**Mechanism.** The proof-context accounts produced by the ZK ElGamal Proof program encode the
source and destination ElGamal pubkeys and the ciphertexts. The settlement program checks that the
context accounts' recorded pubkeys equal those of the quote's bound accounts before invoking the
confidential transfer, and that the context authority is the expected signer.

**Enforced in:** `programs/veil-settlement/src/instructions/settle_confidential_cash.rs`
**Proven by:** `tests/confidential/proof_binding.rs` — a valid proof generated for a *different*
recipient, and a stale context account from a previous transfer.

**Status:** ⬜ Not started

---

## INV-13 — Rollback

> Failure of either leg leaves balances and quote status unchanged.

**Mechanism.** Consequence of INV-01 plus the rule that the status write happens in the same
instruction as the transfers. Called out separately because it needs its own *evidence*: it is not
enough that the code looks atomic, we must observe the post-failure state.

**Enforced in:** runtime semantics + single-instruction design.
**Proven by:** `tests/adversarial/rollback.rs` — snapshot every account before, force leg-two
failure, snapshot after, assert byte equality including `quote.status`.

**Status:** ⬜ Not started

---

## INV-14 — No hidden custody

> The program retains no broader authority than necessary.

**Mechanism.** Escrow vaults scoped to a single quote, owned by the `Quote` PDA, rather than
open-ended delegate approvals over live user wallets. After a terminal state the vaults hold zero
and are closed. The program never holds mint authority, freeze authority, or a delegate on any
account it did not create.

**Enforced in:** vault design; `close_quote`.
**Proven by:** `tests/integration/custody.rs` — after settle/cancel/expire, assert vault balance
is 0, vault is closed, and no user account has a live delegate.

**Status:** ⬜ Not started

---

## INV-15 — Upgrade transparency

> Upgrade authorities are documented, and immutability is never claimed unless actually configured.

**Mechanism.** `docs/DEPLOYMENT.md` records program IDs and the exact upgrade-authority pubkey for
every deployment. The UI displays the upgrade authority. We do **not** claim immutability, because
the devnet deployments will remain upgradeable for iteration.

**Enforced in:** documentation + a UI banner.
**Proven by:** `scripts/verify-deployment.ts` — reads the on-chain `ProgramData` account and
asserts the documented authority matches reality.

**Status:** ⬜ Not started

---

## Traceability matrix

| Invariant | Program code | Test file | Status | What is actually proven today |
|---|---|---|---|---|
| INV-01 Atomicity | `settle_public.rs` | `adversarial/settlement.rs` | ✅ | A settlement bundled with a failing instruction leaves **every** balance and the quote status byte-identical, in both instruction orderings; the same settlement then succeeds alone. |
| INV-02 Conservation | all settle paths | `integration/settlement.rs` | ✅ | Σ bonds and Σ cash across both parties **and both vaults** are identical before and after settlement. |
| INV-03 Exact terms | `state/quote.rs`, `settle_public.rs` | `adversarial/settlement.rs` | 🟠 | Hash proven injective over all 12 bound fields; recomputed and compared on the settle path; substituted mint rejected. The `TermsHashMismatch` branch itself is unreachable while the account constraints fire first — a direct test needs M3's offchain quotes. |
| INV-04 Authorization | account structs | `adversarial/settlement.rs` | ✅ | A third party cannot settle, accept or cancel; the seller cannot cancel after acceptance; a non-admin cannot pause. |
| INV-05 Eligibility | `eligibility-hook/src/lib.rs` | `programs/eligibility-hook` unit tests | 🟠 | `is_eligible_at` proven, including the exclusive expiry boundary. The `execute` hook entrypoint is **deliberately not implemented** (M2). |
| INV-06 Single execution | `settle_public.rs` | `adversarial/settlement.rs` | ✅ | Replaying a settled quote fails, moves nothing, and does not double-count `quotes_settled`. A duplicate `quote_id` fails at PDA creation. Double acceptance fails. |
| INV-07 Expiry | all settle paths | `adversarial/settlement.rs` | ✅ | Clock warped to exactly `expiry`: both settle and accept fail, balances unchanged. Boundary confirmed exclusive. |
| INV-08 No substitution | account structs | `adversarial/settlement.rs` | 🟠 | A substituted mint is rejected. Substituted token *program*, substituted vault and malformed remaining-accounts tests still to come (M2). |
| INV-09 No arbitrary destination | account structs | `adversarial/settlement.rs` | ✅ | Delivery to an attacker-owned bond account fails; payment to an attacker-owned cash account fails; attacker balances stay at 0. |
| INV-10 Safe arithmetic | `math.rs` | `programs/veil-settlement` unit tests | 🟠 | Helpers reject `u64`/`i64` boundary overflow and are used on the counter paths. `overflow-checks = true`. No property/fuzz test yet (M6). |
| INV-11 PDA integrity | account structs | `integration/config.rs` | 🟠 | Canonical bumps stored at init and reused via `bump = account.bump`. A non-canonical-bump attack test is still missing. |
| INV-12 Proof binding | `settle_confidential_cash.rs` | `confidential/` | ⬜ | Not started (M4). `create_quote` rejects `ConfidentialCash` with `ConfidentialNotImplemented` rather than pretending. |
| INV-13 Rollback | single-instruction design | `adversarial/settlement.rs` | ✅ | Whole-snapshot equality assertion, not a spot check: all four user balances plus both vault balances plus quote status. |
| INV-14 No hidden custody | vault design | `integration/settlement.rs` | 🟠 | Cancel refunds in full and **closes** the vault. Escrow is per-quote, never a wallet delegate. `close_quote` for settled quotes is not implemented, so settled vaults linger at zero balance. |
| INV-15 Upgrade transparency | docs + UI | `scripts/verify-deployment.ts` | ⬜ | Not started (M6). |

**Six invariants are now genuinely enforced with adversarial evidence.** The
rest are honestly marked. Note that during M1 the negative tests initially all
passed *vacuously* because `settle_public` was failing for an unrelated reason —
which is exactly why every "must fail" test in this suite is paired with a
positive test proving the operation succeeds when it should.
