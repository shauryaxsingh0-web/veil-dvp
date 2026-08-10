# Veil DvP — Security Invariants

These twenty-one invariants are **acceptance conditions**, not aspirations.

Rules of engagement:

1. Every invariant has an ID, `INV-01` … `INV-21`.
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

**Last verified:** 2026-08-10, M3. `cargo test --workspace` → **104 passed, 0 failed**, against bytecode from a fully clean SBF rebuild.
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

**Status:** ✅ Enforced

---

## INV-02 — Conservation

> Settlement creates and destroys nothing. Units in = units out.

**Mechanism.** The program only ever calls `transfer_checked`. It never calls `mint_to` or `burn`,
and it holds no mint authority over either asset.

**Enforced in:** `programs/veil-settlement/src/instructions/*.rs` (absence of mint/burn CPI)
**Proven by:** `tests/integration/conservation.rs` — assert
`Σ bond_balances_before == Σ bond_balances_after` and the same for cash, across every settlement
path, including the vaults.

**Status:** ✅ Enforced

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

**Status:** 🟠 Partial

---

## INV-04 — Authorization

> Only the correct authority may create, accept, cancel or settle.

**Mechanism.** Anchor `has_one` / explicit `require_keys_eq!` against the `Quote` fields, plus
`Signer` constraints. Seller cancels; buyer accepts and settles; admin manages eligibility.

**Enforced in:** account structs in `programs/veil-settlement/src/instructions/*.rs`
**Proven by:** `tests/adversarial/authorization.rs` — wrong signer for each of the four
operations.

**Status:** ✅ Enforced

---

## INV-05 — Eligibility

> Ineligible, revoked or expired participants cannot receive or send restricted assets.

**Mechanism.** Token-2022 transfer hook. The bond mint carries the `TransferHook` extension
pointing at `eligibility-hook`; the token program CPIs into it on every transfer, and a returned
error fails the whole transfer.

**Enforced in:** `programs/eligibility-hook/src/policy.rs` (decision) and
`instructions/execute.rs` (entrypoint).
**Proven by:** `tests/adversarial/hook.rs` — unapproved sender, unapproved destination, revoked
sender, revoked destination, expired approval, paused registry. Each asserts the exact error and
an unchanged balance, and each has a control in `tests/integration/hook.rs`.

**Status:** ✅ Enforced

---

## INV-06 — Single execution

> A quote settles at most once.

**Mechanism.** Status machine. `settle_*` requires `status == Accepted` and sets `status =
Settled` before returning. A replayed transaction finds `Settled` and fails. Additionally the
vaults are empty after settlement, so even a status bug cannot move value twice.

**Enforced in:** `programs/veil-settlement/src/instructions/settle_public.rs` (status guard)
**Proven by:** `tests/adversarial/replay.rs` — settle, then resubmit the identical instruction;
assert `ErrorCode::InvalidQuoteStatus` and unchanged balances.

**Status:** ✅ Enforced

---

## INV-07 — Expiry

> An expired quote cannot settle.

**Mechanism.** `require!(clock.unix_timestamp < quote.expiry, ErrorCode::QuoteExpired)` in every
settle path. Expiry is exclusive: `now == expiry` is already expired.

**Enforced in:** every settle instruction.
**Proven by:** `tests/adversarial/expiry.rs` — warp the test clock past expiry, attempt settle.

**Status:** ✅ Enforced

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

**Status:** 🟠 Partial

---

## INV-09 — No arbitrary destination

> Assets cannot be redirected to attacker-controlled accounts.

**Mechanism.** Destination token accounts are not free parameters: the bond destination must be
the ATA of `quote.buyer` for `quote.bond_mint`, and the cash destination the ATA of `quote.seller`
for `quote.cash_mint`. Both are derived in-program and compared.

**Enforced in:** `settle_public` / `settle_confidential_cash` account structs.
**Proven by:** `tests/adversarial/destination.rs` — pass an attacker ATA as bond destination.

**Status:** ✅ Enforced

---

## INV-10 — Safe arithmetic

> All arithmetic is checked, with deliberate rounding.

**Mechanism.** `overflow-checks = true` in the release profile, plus explicit
`checked_add`/`checked_sub`/`checked_mul` returning `ErrorCode::MathOverflow`. No floats, no `as`
casts that can truncate a financial amount.

**Enforced in:** `programs/veil-settlement/src/math.rs`, `Cargo.toml` release profile.
**Proven by:** `tests/unit/math.rs` including `u64::MAX` boundary cases, plus a proptest that
`checked_*` never wraps.

**Status:** 🟠 Partial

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

**Status:** 🟠 Partial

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

**Status:** ✅ Enforced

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

**Status:** 🟠 Partial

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

## INV-16 — Transfer-hook non-bypassability

> The eligibility policy is enforced by the **asset**, not by our program or our
> UI. Calling Token-2022 directly must still trigger it, and the hook must
> refuse to run outside a genuine transfer.

**Mechanism.** Two halves.

1. The bond mint carries the Token-2022 `TransferHook` extension, so the token
   program CPIs into `eligibility_hook` on *every* transfer of that mint —
   including transfers that never touch `veil-settlement`.
2. The hook checks the `TransferHookAccount.transferring` flag on both the
   source and destination accounts. Token-2022 sets that flag only for the
   duration of a real transfer. Without this check the hook would be a free
   oracle anyone could invoke with hand-picked accounts.

**Enforced in:** `programs/eligibility-hook/src/policy.rs::assert_transferring`,
called from `instructions/execute.rs`.
**Proven by:** `tests/adversarial/hook.rs`
— `unauthorized_sender_direct_transfer_fails`,
`unauthorized_destination_direct_transfer_fails`,
`hook_refuses_to_run_outside_a_transfer`.
Control: `tests/integration/hook.rs::authorized_direct_token_2022_transfer_succeeds`.

**Status:** ✅ Enforced

---

## INV-17 — Policy-account authenticity

> Compliance state cannot be spoofed. A substituted registry or participant
> record must fail.

**Mechanism.** Three independent layers:

1. The mint's `ExtraAccountMetaList` pins each extra account to a derivation
   recipe. **Token-2022 resolves that recipe itself and rejects a mismatch with
   `AccountResolutionError::IncorrectAccount` before the hook is even invoked.**
2. The hook independently re-runs `ExtraAccountMetaList::check_account_infos`.
3. `policy::load_participant` re-derives the PDA, checks the owning program, the
   Anchor discriminator, and the record's own `registry`/`owner` fields.

Layer 1 pre-empts layer 2 for ordinary transfers, so layer 2 is defence in depth
against a future change in Token-2022's resolution behaviour rather than a
reachable path today. This is stated explicitly rather than claimed as
independent evidence.

**Enforced in:** `instructions/initialize_extra_account_meta_list.rs`,
`instructions/execute.rs`, `policy.rs::load_participant`.
**Proven by:** `tests/adversarial/hook.rs`
— `a_substituted_participant_account_fails`, `a_registry_for_another_mint_fails`,
`omitting_the_hook_accounts_fails`.

**Status:** ✅ Enforced (layer 1 + layer 3; layer 2 unreachable, documented)

---

## INV-18 — Escrow does not launder eligibility

> Recognising settlement escrow vaults must not become a way to move bonds to
> unauthorised wallets.

**Mechanism.** The hook exempts a token account from the participant check only
when `token_account == PDA(["vault", token_account.owner, mint], settlement_program)`.
That set is exactly the vaults the settlement program can sign for — it is not a
blanket permission for that program. The exemption is **one-sided**: the
counterparty must still be an approved participant.

**Enforced in:** `policy.rs::is_settlement_vault`, `policy.rs::authorize_side`.
**Proven by:** `tests/adversarial/hook.rs`
— `revoking_the_buyer_blocks_settlement_and_rolls_the_whole_thing_back`,
`revoking_the_seller_blocks_the_cancel_refund`,
`an_unapproved_seller_cannot_create_a_quote`.
Control: `tests/integration/hook.rs::settlement_still_works_with_a_hook_enabled_bond`.

**Status:** ✅ Enforced

---

## INV-19 — Every lifecycle state has a safe terminal path

> No reachable quote state strands escrowed assets or leaves a quote unclosable,
> **including when the compliance policy refuses a refund.**

**Mechanism.** Expiry is split from withdrawal. `expire_quote` changes status
only and touches no token program, so it always succeeds — the liveness of the
state machine never depends on the eligibility policy. Withdrawal is then a
separate per-party step, and the deadlocked case has an explicit, narrowly
authorised quarantine path.

| From | Escrow present | Terminal route | Proven by |
|---|---|---|---|
| `Created` | bond | `cancel_quote` → `close_quote` | `cancelled_quote_fully_unwinds_and_closes` |
| `Created` (expired) | bond | `expire_quote` → `reclaim_escrow` → `close_quote` | `expired_unaccepted_quote_unwinds_and_closes` |
| `Accepted` (expired) | bond + cash | `expire_quote` → `reclaim_escrow` ×2 → `close_quote` | `expired_accepted_quote_returns_both_legs_and_closes` |
| `Settled` | two empty vaults | `reclaim_escrow` ×2 (zero-amount) → `close_quote` | `settled_quote_recovers_all_rent` |
| any, refund blocked by policy | bond | `expire_quote` → `quarantine_escrow` → `close_quote`, then `release_quarantine` once eligible | `revoked_seller_deadlock_is_resolved_by_quarantine` |

**Status:** ✅ Enforced

---

## INV-20 — Quarantine grants the administrator no claim

> The recovery path must not be a theft backdoor.

**Mechanism.** Three constraints, each tested:

1. The beneficiary is **recomputed from the quote** (seller for the bond leg,
   buyer for the cash leg) and any other value is rejected. It is an instruction
   argument only because Anchor resolves seeds before the handler runs.
2. The destination is `PDA(["vault", quarantine, mint])` — derived, with no free
   account parameter.
3. Withdrawal is `release_quarantine`, which requires the **beneficiary's**
   signature and a destination the beneficiary owns, and still passes through
   the transfer hook.

**Enforced in:** `instructions/quarantine_escrow.rs`, `instructions/release_quarantine.rs`
**Proven by:** `adversarial/lifecycle.rs` — `the_admin_cannot_name_themselves_beneficiary`,
`the_admin_cannot_name_an_arbitrary_beneficiary`, `a_non_admin_cannot_quarantine`,
`a_live_quote_cannot_be_quarantined`, `only_the_beneficiary_can_release_quarantine`,
`quarantine_release_cannot_be_redirected`, `a_refused_release_leaves_the_quarantine_intact`,
`quarantine_cannot_be_released_twice`, `quarantine_is_not_repeatable`.

**Status:** ✅ Enforced

---

## INV-21 — Offchain quote authenticity

> A quote created from an offchain RFQ must carry a genuine Ed25519 signature by
> the seller over **exactly** the terms being created, bound to this program and
> this cluster.

**Mechanism.** No homemade cryptography. The runtime's native Ed25519 precompile
verifies the signature as a condition of the transaction being accepted at all;
the program's job is to prove the precompile verified *the right thing*:

1. the instruction **immediately preceding** this one is the native Ed25519
   program (deterministic relative position);
2. it verifies **exactly one** signature;
3. all three `*_instruction_index` fields are `u16::MAX` — self-contained — so
   the bytes read are the bytes verified. Without this, a precompile instruction
   could verify a signature over a message living in a *different* instruction;
4. the offsets are the canonical layout;
5. the public key equals the seller and the message equals the recomputed
   `terms_hash`.

**Enforced in:** `programs/veil-settlement/src/rfq.rs`,
`instructions/create_quote_signed.rs`
**Proven by:** `tests/adversarial/rfq.rs` — 16 tests: missing verification,
verification after the quote, verification not immediately preceding, unrelated
program, modified terms, wrong signer, wrong cluster domain, wrong program
deployment, wrong nonce, substituted mint, cross-instruction reference,
multi-signature, non-canonical offsets, signature replay, duplicate quote id,
expired expiry. Control: `tests/integration/rfq.rs`.

**Status:** ✅ Enforced

---

## Traceability matrix

| Invariant | Program code | Test file | Status | What is actually proven today |
|---|---|---|---|---|
| INV-01 Atomicity | `settle_public.rs` | `adversarial/settlement.rs`, `adversarial/hook.rs` | ✅ | As M1, **plus** re-proven with a hook-enabled bond: `hooked_settlement_is_discarded_when_the_transaction_fails`, and a hook veto on the bond leg leaves the cash leg uncommitted. |
| INV-02 Conservation | all settle paths | `integration/settlement.rs` | ✅ | Σ bonds and Σ cash across both parties **and both vaults** are identical before and after settlement. |
| INV-03 Exact terms | `state/quote.rs`, `settle_public.rs` | `adversarial/settlement.rs` | 🟠 | Hash proven injective over all 12 bound fields; recomputed and compared on the settle path; substituted mint rejected. The `TermsHashMismatch` branch itself is unreachable while the account constraints fire first — a direct test needs M3's offchain quotes. |
| INV-04 Authorization | account structs | `adversarial/settlement.rs` | ✅ | A third party cannot settle, accept or cancel; the seller cannot cancel after acceptance; a non-admin cannot pause. |
| INV-05 Eligibility | `eligibility-hook/src/{policy,instructions/execute}.rs` | `adversarial/hook.rs`, `integration/hook.rs` | ✅ | Unapproved sender and destination, revoked sender and destination, and expired approval all fail a **real Token-2022 transfer**, each with the exact error and an unchanged balance. Every case has a passing control. |
| INV-06 Single execution | `settle_public.rs` | `adversarial/settlement.rs` | ✅ | Replaying a settled quote fails, moves nothing, and does not double-count `quotes_settled`. A duplicate `quote_id` fails at PDA creation. Double acceptance fails. |
| INV-07 Expiry | all settle paths | `adversarial/settlement.rs` | ✅ | Clock warped to exactly `expiry`: both settle and accept fail, balances unchanged. Boundary confirmed exclusive. |
| INV-08 No substitution | account structs, ELAM | `adversarial/settlement.rs`, `adversarial/hook.rs` | 🟠 | Substituted mint, substituted participant record, foreign registry and omitted hook accounts all rejected. A substituted *token program* is still untested. |
| INV-09 No arbitrary destination | account structs | `adversarial/settlement.rs` | ✅ | Delivery to an attacker-owned bond account fails; payment to an attacker-owned cash account fails; attacker balances stay at 0. |
| INV-10 Safe arithmetic | `math.rs` | `programs/veil-settlement` unit tests | 🟠 | Helpers reject `u64`/`i64` boundary overflow and are used on the counter paths. `overflow-checks = true`. No property/fuzz test yet (M6). |
| INV-11 PDA integrity | account structs | `integration/config.rs` | 🟠 | Canonical bumps stored at init and reused via `bump = account.bump`. A non-canonical-bump attack test is still missing. |
| INV-12 Proof binding | `settle_confidential_cash.rs` | `confidential/` | ⬜ | Not started (M4). `create_quote` rejects `ConfidentialCash` with `ConfidentialNotImplemented` rather than pretending. |
| INV-13 Rollback | single-instruction design | `adversarial/settlement.rs`, `adversarial/hook.rs` | ✅ | Whole-snapshot equality, not a spot check. The critical M2 case: revoking the buyer *after* their cash is escrowed makes settlement fail at the bond leg, and the cash leg is proven not to have moved. |
| INV-14 No hidden custody | vault design, `reclaim_escrow`, `close_quote` | `integration/lifecycle.rs`, `adversarial/lifecycle.rs` | ✅ | Every terminal path now closes both vaults and the quote, with rent returned and proven to increase the seller's lamports. Escrow is per-quote, never a wallet delegate. `close_quote` refuses while a vault is open, so the vaults' authority can never be destroyed out from under them. |
| INV-15 Upgrade transparency | docs + UI | `scripts/verify-deployment.ts` | ⬜ | Not started (M6). |
| INV-19 Safe terminal path | `expire_quote`, `reclaim_escrow`, `close_quote`, quarantine | `integration/lifecycle.rs` | ✅ | Every reachable state has a proven route that returns assets and closes the quote, including the compliance-deadlock case. |
| INV-20 Quarantine grants no claim | `quarantine_escrow.rs`, `release_quarantine.rs` | `adversarial/lifecycle.rs` | ✅ | Admin cannot choose the beneficiary, the destination, or withdraw. Nine adversarial tests. |
| INV-21 Offchain quote authenticity | `rfq.rs`, `create_quote_signed.rs` | `adversarial/rfq.rs` | ✅ | Native Ed25519 precompile + instruction-sysvar introspection. 16 adversarial cases including the cross-instruction reference attack. |

**Thirteen invariants are now enforced with adversarial evidence** (INV-01, 02,
04, 05, 06, 07, 09, 13, 14, 16, 17, 18, 19, 20 — with INV-17 carrying a
documented caveat about which layer is reachable). Four remain partial
(INV-03, 08, 10, 11) and two not started (INV-12, INV-15).

Note that during M1 the negative tests initially all passed *vacuously* because
`settle_public` was failing for an unrelated reason. That is why every "must
fail" test in this suite is paired with a control proving the operation succeeds
when the attacked condition is removed, and why the M2 suite asserts the **exact
error** rather than merely `is_err()`.
