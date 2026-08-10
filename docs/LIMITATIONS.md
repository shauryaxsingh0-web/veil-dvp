# Veil DvP — Known Limitations

Honest inventory. Every entry here is a thing the code does **not** do, stated
plainly rather than implied by omission.

**Status as of 2026-08-10:** M0–M3 complete, 104 tests passing.

---

## M3 — the signed RFQ is one step short of a fully delegated RFQ

`create_quote_signed` verifies a genuine Ed25519 signature by the seller over
the domain-separated terms hash, using the runtime's native precompile and
instruction-sysvar introspection. All of that machinery is real and tested.

**But the seller must still sign the transaction.** Escrowing the bond moves the
seller's own tokens, and Token-2022 requires their authority to do that. So the
buyer cannot yet take a seller's signed RFQ and submit it alone.

What the signature does buy today:

- a **portable artifact** a buyer can verify offchain before broadcasting;
- a guarantee that a relayer or compromised frontend cannot alter any bound
  field between negotiation and creation;
- binding to this program deployment and this cluster domain.

Closing the gap needs either a delegate approval (rejected under INV-14 — see
`ARCHITECTURE.md` §5) or a pre-funded seller vault, which changes the custody
model. Deferred rather than bodged.

---

## M2 — the hook's own account-resolution check is unreachable

Token-2022 v10 resolves the ExtraAccountMetaList itself and rejects a mismatch
with `AccountResolutionError::IncorrectAccount` **before** invoking the hook. The
hook independently re-runs `check_account_infos`, but no ordinary transfer can
reach that code. It is defence in depth against a change in Token-2022, not
independently exercised evidence. INV-17 records this.

## M2 — a compromised registry admin is not defended against

The admin can approve anyone. This is a demo registry, not a governance system.

## Lifecycle — quarantine does not unlock assets for an ineligible holder

By design. A permanently revoked seller never gets the bonds back. Quarantine
frees the *quote lifecycle* (rent recovery, closure), not the compliance
question. Anything else would be a compliance system with an override.

## Lifecycle — quarantine is only exercised on the bond leg

The cash mint carries no hook, so its refund cannot deadlock. The instruction
supports either leg; only the bond path has tests.

## INV-08 — substituted *token program* is untested

Substituted mint, participant, registry and omitted-accounts cases are all
covered. Passing a different token program is not yet.

## INV-03 — the `TermsHashMismatch` branch is unreachable on the settle path

Account constraints fire first. The hash is still recomputed and compared as
defence in depth, and the signed-RFQ path exercises hash mismatch directly.

## Everything is LiteSVM with Token-2022 v10

No devnet deployment yet. Devnet runs Token-2022 v11. The v10→v11 assumption
underpins the whole M2 evidence base and is unverified.

## Confidential transfers are not implemented (M4)

`create_quote` rejects `SettlementMode::ConfidentialCash` with
`ConfidentialNotImplemented` rather than pretending.

Phase A of M4 established that the ZK ElGamal Proof program **is live and
invocable on devnet** (`docs/M4_FEASIBILITY.md`). It did **not** complete the
confidential-transfer lifecycle, because the devnet faucet is IP rate-limited and
the deploy wallet holds 0 SOL. So transaction size, compute cost and
proof-context rent are **unmeasured**, and the central feasibility question —
whether a confidential cash leg and a hooked bond leg fit in one atomic
transaction — is **unanswered**.

No privacy claim of any kind is made yet. The privacy threat model (Phase B) and
implementation (Phase C) are deliberately not started.

## A correction worth remembering

From M0 until 2026-08-10 this repo asserted the ZK program had been "re-enabled
devnet 2026-04/05, mainnet 2026-06", sourced from GitHub issue comments and never
checked against a cluster. The conclusion happened to be right; the method was
not. During the Phase A probe the *opposite* error nearly replaced it — feature
accounts read enable → disable → never-re-enabled on every cluster, which would
have produced a confident and wrong NO-GO. Only invoking the program settled it.
