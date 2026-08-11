# INV-22 — Exact Confidential Payment Binding

**Design note · 2026-08-11 · IMPLEMENTED (commit `b6db861`) and EXECUTED ON A
VALIDATOR (commit `6dd6a3c`); STILL NOT ENFORCED — the attacks have not run.**

The mechanism in §4 is implemented in `programs/veil-settlement/src/confidential_binding.rs`,
covered by 17 host-side tests plus 4 module unit tests, and since `6dd6a3c` it
runs as part of a real confidential settlement on a validator. What has *not*
happened is the adversarial half: no underpayment attempt has been made and
rejected. INV-22 is therefore *implemented and exercised*, not *enforced* — §6.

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
- Curve work on chain: 2 `multiply_ristretto` + 2 `add_ristretto`. Needs
  measuring against the ~196,000 CU worst-case projection.

## 6. Status

**Implemented, executed, NOT YET ENFORCED.**

Since 2026-08-11 the mechanism in §4 runs on a real validator as part of a
complete confidential settlement (`scripts/run-m4-integrated-settlement.sh`,
`artifacts/m4-integrated-settlement.json`). The fourth proof context is built,
verified by the ZK ElGamal Proof program, read by `settle_confidential`, and the
settlement it authorises delivers **exactly** the committed amount — the seller
decrypts 95,000.000000 with their own key, which is the price the quote
committed to and never wrote down.

That is the happy path. `INV-22` must still not be marked enforced, because
**the attacks have not been run**: a mechanism that accepts the honest case is
not yet shown to reject the dishonest one. Enforcement requires all three of

1. underpayment — a binding proof whose `first_ciphertext` commits to less than
   `quote.cash_commitment` → expect `AmountBindingCommitmentMismatch`;
2. a binding proof about a **different** transfer → expect
   `AmountBindingTransferMismatch`;
3. a binding proof under the wrong destination key → expect
   `AmountBindingDestinationKeyMismatch`;

executed against the real integrated program and observed to fail **with
balances unchanged**.

Until then `docs/LIMITATIONS.md` must continue to state plainly that the
confidential path does not demonstrably enforce exact payment.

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
