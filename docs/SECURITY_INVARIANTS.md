# Veil DvP — Security Invariants

These twenty-two invariants are **acceptance conditions**, not aspirations.

Rules of engagement:

1. Every invariant has an ID, `INV-01` … `INV-22`.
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

**Last verified:** 2026-08-12, M4. Executed and observed in this release run:

- `cargo test --workspace` → **188 passed, 0 failed**, against bytecode from a
  clean SBF rebuild.
- `cargo test --locked --manifest-path tools/m4-balance-verifier/Cargo.toml` →
  **17 passed**.
- `bash scripts/verify.sh --full` → **21 checks pass**, including a complete
  confidential settlement on an isolated local validator with **20/20 claims**
  holding (`artifacts/m4-integrated-settlement.json`).
- `cargo fmt --check` and `cargo clippy --workspace --all-targets -D warnings`
  both clean; `anchor build` emits zero warnings.

Two invariants changed status in this milestone: **INV-12 is now enforced** (it
was `⬜ Not started` through M3, because confidential settlement did not exist),
and **INV-10 is now enforced** (the property tests it was waiting for are in
`tests/unit/properties.rs`). **INV-22 is new.** Nothing was downgraded.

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
**Proven by:** the module's own unit tests for `u64`/`i64` boundary cases, plus
**property tests over randomised inputs** in `tests/unit/properties.rs` —
`checked_add_never_wraps`, `checked_sub_never_wraps`, `checked_mul_never_wraps`,
`checked_i64_arithmetic_never_wraps`. Each asserts the helper's result against
the value computed in a wider type, so a wrap is detected rather than assumed
impossible.

**Status:** ✅ Enforced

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

**Mechanism.** A proof-context account is only meaningful because the ZK ElGamal
Proof program vouched for it, and that is only true if the ZK program *owns* it.
`read_proof_context` therefore checks three things before a single byte is
trusted — owner is `ZK_ELGAMAL_PROOF_PROGRAM_ID`, length is at least the layout's
size, and the `proof_type` discriminant is the expected one — and only then hands
back the context body.

On top of that, `settle_confidential` binds each context to *this* transfer by
reading the ElGamal keys off the two real token accounts and comparing:

| Context | Bound field | Compared against |
|---|---|---|
| Ciphertext-commitment equality | `pubkey` (bytes 0..32) | the **cash vault's** ElGamal key |
| Grouped-ciphertext validity | `first_pubkey` (0..32) | the **cash vault's** ElGamal key |
| Grouped-ciphertext validity | `second_pubkey` (32..64) | the **seller's** ElGamal key |
| Batched range | — | carries no key; ownership, type and length are all Veil can check, and Token-2022 ties it to the other two |

Checking `second_pubkey` is what stops a proof built for a **different
recipient** from being replayed into this settlement.

Token-2022 re-checks all of this itself. Doing it in Veil as well is not
redundant ceremony: a mismatch fails with a Veil error that *names which proof
was wrong*, and it keeps the binding explicit at the one place a reader looks to
understand what a Veil settlement guarantees.

**Enforced in:** `programs/veil-settlement/src/instructions/settle_confidential.rs`
(`read_proof_context`, `elgamal_pubkey_of`, and the tagged block in
`handle_settle_confidential`).

**Proven by:**
- `tests/confidential/binding.rs` — `wrong_proof_type_is_rejected`,
  `wrong_proof_program_owner_is_rejected`, `truncated_context_is_rejected`,
  `another_destination_key_is_rejected`, `another_vault_key_is_rejected`,
  `another_destination_ciphertext_is_rejected`.
- `tests/confidential/escrow_guards.rs` —
  `a_proof_context_not_owned_by_the_zk_program_is_rejected`,
  `guards_are_checked_before_the_untrusted_account_is_read`.
- **On a real validator:** attack 3 of the INV-22 set states the binding proof
  under a third party's ElGamal key and is rejected with
  `AmountBindingDestinationKeyMismatch`, balances unchanged
  (`artifacts/m4-integrated-settlement.json`).

**Status:** ✅ Enforced

> **Note on a corrected tag.** Through M4 the enforcement block in
> `settle_confidential.rs` was commented `// INV-21` — a copy error, since
> INV-21 is the offchain-RFQ invariant and has nothing to do with proof
> contexts. That made `rg "INV-12" programs/` find only `error.rs` and wrongly
> suggest the invariant was unenforced. The tag now reads `INV-12`.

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

**Status:** ✅ Enforced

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

## INV-22 — Exact confidential payment binding

> The confidential amount actually transferred to the seller equals **exactly**
> the amount committed in the signed quote. A buyer cannot take delivery while
> underpaying.

**Why this needs its own invariant.** The three standard confidential-transfer
proofs establish that the transfer is *well formed*: the sender owns the balance,
the ciphertexts are consistent under all three keys, and no value is created.
**None of them binds the transferred amount to anything agreed earlier.** Without
INV-22 a buyer could settle a confidential quote while underpaying, and only the
seller's own later decryption would reveal it. That is a delivery-versus-payment
failure, not a privacy nicety.

**Mechanism.** A fourth proof context, `CiphertextCiphertextEquality`
(discriminant 2, 225-byte account), plus five checks in
`confidential_binding::verify_amount_binding`:

1. the context is owned by the ZK ElGamal Proof program, is at least 225 bytes,
   and has `proof_type == 2`;
2. `first_pubkey` equals the **cash vault's** ElGamal key (the buyer's);
3. `second_pubkey` equals the **seller's** ElGamal key;
4. `first_ciphertext` **byte-equals `quote.cash_commitment`** — this is what ties
   the proof to the immutable signed quote, which has been inside the terms hash
   since creation (INV-03);
5. `second_ciphertext` byte-equals the transfer's own destination ciphertext,
   **recombined on chain** from the validity context's low and high halves:
   `ct = ct_lo + ct_hi · 2¹⁶`, using `solana-curve25519` ristretto operations
   (2 × `multiply_ristretto`, 2 × `add_ristretto`), with the destination handles
   extracted at bytes `64..96` because a grouped ciphertext orders its handles
   `source, destination, auditor`.

Step 5 is the load-bearing one. Without it a buyer can supply an equality proof
that is entirely **true and entirely irrelevant** — about a transfer that is not
the one being submitted.

**The protocol consequence, stated rather than hidden.** Building this proof
requires the secret key for `first` *and* the opening for `second`, which only
the buyer holds. So `quote.cash_commitment` must be the agreed price encrypted
under the **buyer's** vault key — and the seller therefore **cannot decrypt it**.
The seller must verify it off chain before signing, by receiving `(amount,
opening)` from the buyer and recomputing the ciphertext. That off-chain reveal is
a real protocol requirement, it is implemented in `tests/src/bin/integrated.rs`,
and the harness also asserts that a *different* amount fails to reproduce the
commitment, so the check is not vacuous. Once the seller signs, the commitment is
immutable.

**Enforced in:** `programs/veil-settlement/src/confidential_binding.rs`
(`verify_amount_binding`), called from
`instructions/settle_confidential.rs::handle_settle_confidential`.

**Proven by:**
- 17 host-side tests in `tests/confidential/binding.rs` plus 4 module unit tests
  — including `underpayment_is_rejected`, `overpayment_is_rejected`,
  `another_quote_commitment_is_rejected`,
  `another_destination_ciphertext_is_rejected`,
  `recombination_matches_an_independently_generated_ciphertext` (the expected
  value is computed with `curve25519-dalek` directly, so it does not come from
  the code under test), and
  `no_plaintext_amount_is_derivable_from_the_bound_values`.
- **Three attacks executed against the real deployed program**, on the same live
  quote that then settles correctly:

| # | Attack | Result |
|---|---|---|
| 1 | A fully coherent transfer of 90,000 instead of 95,000, with its own valid equality, validity and range proofs, and a binding proof that genuinely proves what it claims | rejected · `AmountBindingCommitmentMismatch` |
| 2 | The **honest** binding proof — truly about the agreed price — paired with the cheaper transfer | rejected · `AmountBindingTransferMismatch` |
| 3 | Correct commitment and correct price, binding proof stated under a third party's ElGamal key | rejected · `AmountBindingDestinationKeyMismatch` |

Balances and ciphertexts are byte-identical after every attack, and each
rejection names its own binding failure. **Attack 1 is the one that matters:**
nothing cryptographic is wrong with the submission — every proof verifies and the
ZK program accepts all four contexts. It is the quote's immutable commitment that
refuses it.

A constraint discovered while building the honest path, worth recording because
it shapes how an attack must be written:
`build_ciphertext_ciphertext_equality_proof_data` **refuses to build** on
inconsistent inputs — it checks that `first_ciphertext` decrypts to `amount`
under `first_keypair`, and that `second_ciphertext` is `second_pubkey`'s
encryption of `amount` under `second_opening`. An attacker cannot simply lie to
the prover; attack 1 has to change the commitment it proves about, and attack 2
has to reuse a context built for another transfer.

**Cost, measured rather than assumed:** one extra account and one extra
proof-context transaction. `settle_confidential` is **977 B** (21 accounts, 7
writable) leaving 255 B of margin, and **115,243–197,741 CU** across runs of
identical code — the `find_program_address` bump-miss spread, not INV-22
variance. Worst observed is 2,259 CU under the 200,000 default, so an explicit
`SetComputeUnitLimit` is mandatory.

Full derivation from pinned crate source: [`INV22_DESIGN.md`](./INV22_DESIGN.md).

**Status:** ✅ Enforced

---

## Traceability matrix

| Invariant | Program code | Test file | Status | What is actually proven today |
|---|---|---|---|---|
| INV-01 Atomicity | `settle_public.rs`, `settle_confidential.rs` | `adversarial/settlement.rs`, `adversarial/hook.rs` | ✅ | Both legs in one instruction. Forced leg-two failure leaves balances byte-identical; a hook veto on the bond leg leaves the cash leg uncommitted. Re-proven on a validator for the confidential path. |
| INV-02 Conservation | all settle paths | `integration/settlement.rs` | ✅ | Σ bonds and Σ cash across both parties **and both vaults** identical before and after. The programs contain no `mint_to` or `burn` CPI at all. |
| INV-03 Exact terms | `state/quote.rs`, every settle path | `adversarial/settlement.rs`, `unit/properties.rs`, `confidential/binding.rs` | 🟠 | Hash proven injective over all bound fields, including under randomised property tests (`distinct_terms_never_collide`, `a_single_bit_flip_changes_the_hash`, `transposing_same_width_fields_changes_the_hash`). Recomputed and compared on every settle path; substituted mint rejected; the confidential commitment is proven to be inside the fingerprint. **The `TermsHashMismatch` branch itself remains unreachable** — account constraints fire first — so it is defence in depth, not independently exercised evidence. |
| INV-04 Authorization | account structs | `adversarial/settlement.rs`, `adversarial/confidential_lifecycle.rs` | ✅ | A third party cannot settle, accept or cancel; the seller cannot cancel after acceptance; a non-admin cannot pause; **only the buyer may prepare the escrow or withdraw the residual**. |
| INV-05 Eligibility | `eligibility-hook/src/{policy,instructions/execute}.rs` | `adversarial/hook.rs`, `integration/hook.rs` | ✅ | Unapproved sender and destination, revoked sender and destination, and expired approval all fail a **real Token-2022 transfer**, each with the exact error and an unchanged balance. Every case has a passing control. |
| INV-06 Single execution | `settle_public.rs`, `settle_confidential.rs` | `adversarial/settlement.rs` + validator | ✅ | Replaying a settled quote fails and moves nothing; duplicate `quote_id` fails at PDA creation; double acceptance fails. On a validator, **a replay with the identical four-proof set is rejected**, and so is a replayed withdrawal. |
| INV-07 Expiry | all settle paths | `adversarial/settlement.rs`, `adversarial/confidential_lifecycle.rs` | ✅ | Clock warped to exactly `expiry`: settle, accept and **prepare** all fail, balances unchanged. Boundary confirmed exclusive. |
| INV-08 No substitution | account structs, ELAM | `adversarial/settlement.rs`, `adversarial/hook.rs`, `adversarial/confidential_lifecycle.rs` | 🟠 | Substituted mint, substituted participant record, foreign registry, omitted hook accounts and **a substituted vault that does not resolve** are all rejected. **A substituted _token program_ is still untested** — see `docs/LIMITATIONS.md`. |
| INV-09 No arbitrary destination | account structs | `adversarial/settlement.rs`, `adversarial/confidential_lifecycle.rs` | ✅ | Delivery to an attacker-owned bond account fails; payment to an attacker-owned cash account fails; **the confidential residual cannot be redirected to another account**; attacker balances stay at 0. |
| INV-10 Safe arithmetic | `math.rs`, release profile | `unit/properties.rs`, module unit tests | ✅ | `overflow-checks = true`, and **property tests over randomised inputs** assert `checked_add`/`sub`/`mul` and the `i64` helpers never wrap, each checked against a wider-type computation. |
| INV-11 PDA integrity | account structs | `integration/config.rs`, `unit/seed_parity.rs` | 🟠 | Canonical bumps stored at init and reused via `bump = account.bump`; the hook's and the settlement program's `"vault"` seed constants are asserted unable to drift apart. **A non-canonical-bump attack test is still missing.** |
| INV-12 Proof binding | `settle_confidential.rs` | `confidential/binding.rs`, `confidential/escrow_guards.rs` + validator | ✅ | Context owner, length and `proof_type` all checked before any byte is trusted; equality and validity contexts bound to the vault's and the seller's ElGamal keys. Wrong type, wrong owner, truncated context, foreign vault key and foreign destination key are each rejected by name. **Was `⬜` through M3 because confidential settlement did not exist.** |
| INV-13 Rollback | single-instruction design | `adversarial/settlement.rs`, `adversarial/hook.rs` | ✅ | Whole-snapshot equality, not a spot check. The critical case: revoking the buyer *after* their cash is escrowed makes settlement fail at the bond leg, and the cash leg is proven not to have moved. On a validator, all three INV-22 attacks leave balances **and ciphertexts** byte-identical. |
| INV-14 No hidden custody | vault design, `reclaim_escrow`, `close_quote` | `integration/lifecycle.rs`, `adversarial/lifecycle.rs` + validator | ✅ | Every terminal path closes both vaults and the quote with rent returned. Escrow is per-quote, never a wallet delegate — **`no delegate exists anywhere` is asserted on a real validator**, including on a confidential vault owned by a PDA. `close_quote` refuses while a vault is open. |
| INV-15 Upgrade transparency | docs + UI | `scripts/verify-deployment.ts` | ⬜ | **Not started, and not startable yet** — it asserts a deployed program's on-chain upgrade authority, and no program has ever been deployed to a public cluster. Blocked on deployment, not on effort. |
| INV-16 Non-bypassability | `policy.rs::assert_transferring` | `adversarial/hook.rs` | ✅ | Direct Token-2022 transfers by unapproved parties fail; invoking the hook outside a real transfer fails with `ProgramCalledOutsideOfTransfer`. Control: an authorised direct transfer succeeds. |
| INV-17 Policy-account authenticity | ELAM init, `execute.rs`, `policy.rs` | `adversarial/hook.rs` | ✅ | Substituted participant, foreign registry and omitted accounts all rejected. **Carries a documented caveat:** Token-2022 v10 resolves the ELAM itself and pre-empts the hook's own re-check, so layer 2 is defence in depth rather than a reachable path. |
| INV-18 Escrow does not launder eligibility | `policy.rs::{is_settlement_vault,authorize_side}` | `adversarial/hook.rs` | ✅ | Vaults recognised structurally, and the exemption is one-sided: revoking the buyer blocks settlement and rolls everything back; revoking the seller blocks the cancel refund. |
| INV-19 Safe terminal path | `expire_quote`, `reclaim_escrow`, `close_quote`, quarantine, `withdraw_confidential_escrow` | `integration/lifecycle.rs`, `adversarial/confidential_lifecycle.rs` + validator | ✅ | Every reachable state has a proven route that returns assets and closes the quote, **now including the prepared-confidential case**: the residual is withdrawn, both vaults close and the quote closes, all rent recovered. Reclaiming a confidential vault before withdrawing is refused **by name**. Expiry of a confidential quote moves nothing. |
| INV-20 Quarantine grants no claim | `quarantine_escrow.rs`, `release_quarantine.rs` | `adversarial/lifecycle.rs` | ✅ | Nine adversarial tests: the admin cannot choose the beneficiary, the destination, or withdraw. On a prepared confidential vault the admin gets `NothingToQuarantine` — **a confidential balance cannot be seized.** |
| INV-21 Offchain quote authenticity | `rfq.rs`, `create_quote_signed.rs` | `adversarial/rfq.rs` | ✅ | Native Ed25519 precompile plus instruction-sysvar introspection. 16 adversarial cases including the cross-instruction reference attack and non-canonical offsets. |
| INV-22 Exact payment binding | `confidential_binding.rs`, `settle_confidential.rs` | `confidential/binding.rs` + validator | ✅ | 17 host tests plus 4 module unit tests, and **three underpayment attacks rejected against the real deployed program on the same live quote that then settles correctly**, each naming its own binding failure, with balances and ciphertexts unchanged. |

### Where that leaves the set

**Eighteen invariants are enforced with adversarial evidence** — INV-01, 02, 04,
05, 06, 07, 09, 10, 12, 13, 14, 16, 17, 18, 19, 20, 21, 22 (with INV-17 carrying
its documented caveat about which layer is reachable).

**Three remain partial**, each for a specific and stated reason rather than for
want of attention:

| Invariant | What is missing | Why it is not merely undone |
|---|---|---|
| INV-03 | A directly-exercised `TermsHashMismatch` | Account constraints fire first, so the branch is unreachable on the settle path. Reaching it needs a path where the accounts are valid but the terms are not. |
| INV-08 | A substituted **token program** | The `token_program` address is constrained, but no test passes a different one. This is a genuine gap and is small. |
| INV-11 | A non-canonical-bump attack | Bumps are stored at init and reused, so the attack should fail — *should* is exactly the word this project does not accept. |

**One is not started and cannot be:** INV-15 asserts a deployed program's
on-chain upgrade authority, and nothing has been deployed to a public cluster.

### A methodological note that still applies

During M1 the negative tests initially all passed **vacuously**, because
`settle_public` was failing for an unrelated reason. That is why every "must
fail" test in this suite is paired with a control proving the operation succeeds
when the attacked condition is removed, and why the suite asserts the **exact
error** rather than merely `is_err()`. The same discipline is why the INV-22
attacks run against the *same live quote* that then settles correctly: a refusal
is only evidence if the thing refusing is demonstrably capable of accepting.
