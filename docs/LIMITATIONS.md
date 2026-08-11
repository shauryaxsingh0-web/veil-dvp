# Veil DvP — Known Limitations

Honest inventory. Every entry here is a thing the code does **not** do, stated
plainly rather than implied by omission.

**Status as of 2026-08-11:** M0–M3 complete, M4 Phase A complete (feasibility
only). 118 workspace tests plus 17 in the isolated confidential-balance
verifier.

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

## `settle_public` has no compute-budget instruction, and its cost is a range

Discovered while measuring M4 headroom, but it is a property of the **shipped
public path**, not of M4.

A hooked settlement's compute cost varies with the addresses involved:
**86,413 … 176,382 CU** measured across 8 fixtures. Six PDAs are searched with
`find_program_address` during a settlement — the two vaults, which
`settle_public` declares with a bare `bump`, plus the hook's ELAM address check
and the registry and two participant PDAs that Token-2022 resolves from the ELAM
seed recipes. Each costs roughly 1,500 CU per bump attempt, and the canonical
bump depends on addresses that are effectively random.

`settle_public` is submitted with no `SetComputeUnitLimit`, so it runs against
the 200,000 default. An unlucky-but-legal set of addresses can approach that
ceiling and fail for a reason unrelated to the settlement's logic.

Two independent mitigations, neither applied yet (M1–M3 behaviour is frozen for
this milestone):

- attach an explicit `SetComputeUnitLimit` to every settlement — mandatory for a
  confidential settlement regardless, see `docs/M4_FEASIBILITY.md` §10;
- store the vault bumps at `create_quote` and use `bump = quote.vault_bump`,
  removing two of the six searches. The other four live in Token-2022 and the
  hook's account-resolution contract and are not ours to remove.

Pinned by `tests/confidential/layout.rs::hooked_settlement_compute_is_a_range_not_a_point`.

## Neither Veil program has been deployed to any cluster

All M1–M3 evidence is LiteSVM. One consequence surfaced during the M4 CPI spike:
Agave 4.1.2 **refuses to load an sbpf v0 executable** —
`Detected sbpf_version required by the executable which are not enabled` — and
v0 is what `cargo build-sbf` still defaults to, including under the 3.1.10
toolchain Anchor pins. The 3.1.10 platform-tools (v1.52) have no
`sbpfv3-solana-solana` target at all, so they cannot produce a loadable
executable for a 4.x validator.

The spike program was therefore built with the **4.1.2** toolchain and
`--arch v3`. The same constraint will apply the first time `veil-settlement` and
`eligibility-hook` are deployed to devnet, and it is unaddressed: `anchor build`
still produces v0.

## Confidential transfers are not implemented (M4)

`create_quote` rejects `SettlementMode::ConfidentialCash` with
`ConfidentialNotImplemented` rather than pretending.

Phase A is now complete and is **feasibility only** — see
`docs/M4_FEASIBILITY.md` for the full account. In short: the ZK ElGamal proof
program is invocable, the whole confidential lifecycle runs, every confidential
balance has been independently **decrypted** and reconciled across two clean
runs, proof contexts survive between preparation and settlement, the final
transfer can be built independently of the CLI, replay is rejected both before
and after context closure, the transfer works **by CPI with a program-signed PDA
authority** (so INV-14 needs no weakening), and a realistic Veil settlement has
been **serialized** at 944 B legacy / 701 B v0-with-ALT against the 1,232 B cap.

What remains open:

- **`settle_confidential` does not exist.** Every layout number is a projection
  over measured components, not a measurement of Veil code.
- **Custody of the vault's ElGamal and AES keys is unresolved.** A PDA has no
  secret key and cannot derive confidential keys from a signature; the CPI spike
  used a throwaway custodian keypair. This is a *confidentiality-key* custody
  question, distinct from the *token* custody question INV-14 governs, and it is
  the central Phase B design problem.
- **The two legs have never run in one transaction.** They are measured
  separately and added.

No privacy claim of any kind is made yet. The privacy threat model (Phase B) and
implementation (Phase C) are deliberately not started.

## A correction worth remembering

From M0 until 2026-08-10 this repo asserted the ZK program had been "re-enabled
devnet 2026-04/05, mainnet 2026-06", sourced from GitHub issue comments and never
checked against a cluster. The conclusion happened to be right; the method was
not. During the Phase A probe the *opposite* error nearly replaced it — feature
accounts read enable → disable → never-re-enabled on every cluster, which would
have produced a confident and wrong NO-GO. Only invoking the program settled it.
