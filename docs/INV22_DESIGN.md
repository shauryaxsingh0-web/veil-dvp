# INV-22 — Exact Confidential Payment Binding

**Design note · 2026-08-11 · ENFORCED (commit `0b19e1d`).**

The mechanism in §4 is implemented in `programs/veil-settlement/src/confidential_binding.rs`,
covered by 17 host-side tests plus 4 module unit tests, executes as part of a
real confidential settlement on a validator (`6dd6a3c`), and **refuses three
distinct underpayment attacks against the real deployed program with balances
unchanged** (`0b19e1d`). See §6 for exactly what was executed.

This document exists because the mechanism below was worked out from pinned
crate source, and re-deriving it is the expensive part. Every structure, field
order and constant here was **read from the vendored crates**, not assumed.

## 1. The gap being closed

`settle_confidential` (implemented, commit `b549ffa`) consumes the three
standard confidential-transfer proofs. Those prove the transfer is *well
formed*: the sender owns the balance, the ciphertexts are valid under all three
keys, and no value is created. **None of them binds the transferred amount to
`quote.cash_commitment`.**

Consequence: a buyer can settle a confidential quote while underpaying, and only
the seller's own later decryption reveals it. That is a real
delivery-versus-payment failure on the confidential path.

## 2. Verified facts from pinned source

| Fact | Value | Source |
|---|---|---|
| Equality proof type | `CiphertextCiphertextEquality`, discriminant **2** | `solana-zk-sdk-4.0.0` `proof_data/mod.rs` |
| Its context layout | `first_pubkey(32) ‖ second_pubkey(32) ‖ first_ciphertext(64) ‖ second_ciphertext(64)` = **192 B body** | `proof_data/ciphertext_ciphertext_equality.rs:54` |
| Account size | `33 + 192` = **225 B** (authority 32 ‖ proof_type 1 ‖ body) | `zk_elgamal_proof_program/state.rs:28` |
| Prover needs | `first_keypair` (**secret key** for `first`) **and** `second_opening` (**randomness** for `second`) and the amount | `CiphertextCiphertextEqualityProofData::new` |
| Amount split | `TRANSFER_AMOUNT_LO_BITS = 16` | `spl-token-confidential-transfer-proof-generation-0.5.1/src/lib.rs:22` |
| Recombination | `ct = ct_lo + ct_hi · 2^16` (ristretto) | `try_combine_lo_hi_ciphertexts`, same crate |
| Grouped ciphertext (3 handles) | `commitment(32) ‖ handle_source(32) ‖ handle_dest(32) ‖ handle_auditor(32)` = 128 B | `solana-zk-sdk-4.0.0` `encryption/pod/grouped_elgamal.rs:132` |
| On-chain curve ops | `solana-curve25519` `add_ristretto` / `multiply_ristretto`, with **both** a host (dalek) and an SBF (syscall) implementation | `solana-curve25519-3.1.14/src/ristretto.rs` |

The dual host/SBF implementation matters: the same validation code is testable
off-chain and runs on-chain unchanged.

## 3. Who can prove what — the binding constraint

`CiphertextCiphertextEqualityProofData::new` requires the **secret key for
`first`** and the **opening for `second`**. That fixes the role assignment:

- The **buyer** holds the cash vault's ElGamal secret and chooses the transfer
  randomness, so the buyer holds the opening of the destination ciphertext.
- Therefore `first` must be under the **buyer's vault key** and `second` is the
  **transfer's destination ciphertext** under the seller's key.
- Therefore **`quote.cash_commitment` must be the agreed amount encrypted under
  the buyer's cash-vault ElGamal key.**

### The consequence that must not be glossed over

The seller cannot decrypt a commitment held under the buyer's key. So the seller
must verify it **off chain, before signing**, by receiving `(amount, opening)`
from the buyer and recomputing the ciphertext. Once the seller signs, the
commitment is immutable — it is already inside the terms hash (INV-03), so
neither the buyer nor a compromised frontend can swap it afterwards.

This off-chain reveal step is a **new protocol requirement** and must be
documented in `ARCHITECTURE.md` and `MASTER_SPEC.md`, not left implicit.

## 4. The mechanism

Add a fourth proof context, `amount_equality_proof_context`, and validate:

1. `owner == ZK_ELGAMAL_PROOF_PROGRAM_ID`
2. `proof_type == 2` (`CiphertextCiphertextEquality`)
3. `len >= 225`
4. `first_pubkey  == cash_vault.elgamal_pubkey` (the buyer's vault key)
5. `second_pubkey == seller_cash_account.elgamal_pubkey`
6. `first_ciphertext == quote.cash_commitment` — **byte compare**, and this is
   the step that ties the proof to the immutable signed quote
7. `second_ciphertext == combine(dest_lo, dest_hi)` where each half is
   **byte-extracted** from the validity proof context:
   - `dest_lo = grouped_ciphertext_lo[0..32] ‖ grouped_ciphertext_lo[64..96]`
   - `dest_hi = grouped_ciphertext_hi[0..32] ‖ grouped_ciphertext_hi[64..96]`
   - `combine(a,b).commitment = a.commitment + b.commitment · 2^16`
   - `combine(a,b).handle     = a.handle     + b.handle     · 2^16`

Step 7 is what stops the buyer supplying an equality proof about a ciphertext
that has nothing to do with the transfer actually being submitted. Steps 6 and 7
together are the binding: *the amount committed in the signed quote* equals *the
amount this transfer delivers to this recipient*.

Offsets for the destination handle are `64..96` because the grouped ciphertext
orders handles `source, destination, auditor`, matching the pubkey order
`first, second, third` in the validity context.

## 5. Cost

- One extra account in `settle_confidential`. **Re-measured, not assumed:**
  legacy **977 B** (21 accounts, 7 writable, 1 signer) leaving **255 B** margin;
  v0 + ALT **734 B** leaving **498 B**. The old 944 B / 701 B figures are
  superseded.
- One extra proof-context creation transaction (225 B account; rent ≈ 2.6 M
  lamports, recovered on close).
- Curve work on chain: 2 `multiply_ristretto` + 2 `add_ristretto`. **Measured**
  as part of the whole instruction: `settle_confidential` consumed
  **116,741–197,741 CU** across two runs of identical code. The spread is the
  `find_program_address` bump-miss effect already documented for `settle_public`,
  not INV-22 variance. Worst observed is 2,259 under the 200,000 default, so an
  explicit `SetComputeUnitLimit` is mandatory.

## 6. Status

**ENFORCED**, on the strength of executed attacks rather than of the code
reading correctly.

The happy path runs (`scripts/run-m4-integrated-settlement.sh`,
`artifacts/m4-integrated-settlement.json`): the fourth proof context is built,
verified by the ZK ElGamal Proof program, read by `settle_confidential`, and the
settlement it authorises delivers **exactly** the committed amount — the seller
decrypts 95,000.000000 with their own key, which is the price the quote
committed to and never wrote down.

And the adversarial half now runs too, **against the same live quote**, before
that settlement — so the quote that refuses the underpayment is provably the one
that then accepts the correct payment:

| # | Attack | Result |
|---|---|---|
| 1 | A coherent transfer of 90,000 instead of 95,000, with its own equality, validity and range proofs and a binding proof that genuinely proves what it claims | rejected, `AmountBindingCommitmentMismatch` |
| 2 | The **honest** binding proof — truly about the agreed price — paired with the cheaper transfer | rejected, `AmountBindingTransferMismatch` |
| 3 | Correct commitment and price, binding proof stated under a third party's ElGamal key | rejected, `AmountBindingDestinationKeyMismatch` |

Each rejection names its own failure, and balances and ciphertexts are
byte-identical afterwards.

Attack 1 is the one that matters: every individual proof verifies, and the ZK
program accepts all four contexts. Nothing cryptographic is wrong with the
attacker's submission. It is the quote's immutable commitment — inside the terms
hash since creation (INV-03) — that refuses it.

Attack 2 earns its place separately: a proof can be *true and irrelevant*. That
is exactly the failure step 7 of §4 exists to catch, and without it the binding
would be decoration.

### A constraint discovered while building the honest path

`build_ciphertext_ciphertext_equality_proof_data` **refuses to build** when its
inputs are inconsistent: it checks that `first_ciphertext` decrypts to `amount`
under `first_keypair`, and that `second_ciphertext == second_pubkey.encrypt_with(amount, second_opening)`.
So an attacker cannot simply lie to the prover. Attack 1 has to change the
commitment it proves about, and attack 2 has to reuse a context built for another
transfer. Both are still real attacks — this only shapes how they must be
written.

### The off-chain reveal now exists

§3 called the `(amount, opening)` reveal a new protocol requirement. It is
implemented and executed in `tests/src/bin/integrated.rs`: the seller recomputes
the commitment from the buyer's disclosed amount and opening before signing, and
the harness also asserts that a *different* amount fails to reproduce it — so the
check is not vacuous.
