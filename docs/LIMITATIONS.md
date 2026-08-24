# Veil DvP — Known Limitations

Honest inventory. Every entry here is a thing the code does **not** do, stated
plainly rather than implied by omission.

**Status as of 2026-08-12.** M0–M4 complete. A real confidential settlement
executes end to end against an isolated local validator, INV-22 is enforced by
executed attack, and the confidential lifecycle terminates. **188** workspace
tests, **17** in the isolated confidential-balance verifier, **75** frontend
tests across 9 suites, and **20/20** settlement claims.

**Nothing has ever been deployed to a public cluster.** That is the single
largest limitation on this page and the reason the project describes itself as a
pre-deployment release candidate.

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

## The LiteSVM evidence base runs against Token-2022 v10

LiteSVM 0.10 bundles Token-2022 **v10**; devnet runs **v11**. The v10→v11
assumption underpins the whole M2 eligibility evidence base and is **unverified**.

This is narrower than it was: the confidential evidence — the integrated
settlement, INV-22, the terminal routes — runs against a **real validator with
the real Token-2022 program cloned from devnet**, so that half is not affected.
It is the hook and lifecycle suites, which are LiteSVM, that carry the
assumption.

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

## INV-11 — a non-canonical-bump attack is untested

Canonical bumps are stored at init and thereafter reused via `bump = account.bump`
rather than recomputed from caller input, so a supplied non-canonical bump
*should* fail. "Should" is exactly the word this project does not accept, and no
test currently drives it.

## The confidential path — what is done, and what is still open

**Implemented and executed**, not reasoned about. `create_quote_confidential`,
`prepare_confidential_escrow`, `settle_confidential` and
`withdraw_confidential_escrow` all exist and all run against a real validator
(`scripts/run-m4-integrated-settlement.sh`,
`artifacts/m4-integrated-settlement.json`, 20/20 claims). The
`ConfidentialNotImplemented` gate is retired — the error code still exists in
`error.rs` but no instruction returns it, because there is no longer anything for
it to refuse.

Three things that were open through Phase A are now closed and are recorded here
so the history is not lost:

- ~~INV-22 is not enforced.~~ **Closed 2026-08-11.** Three underpayment attacks
  executed against the real deployed program and rejected with balances
  unchanged, each naming its own binding failure. See `docs/INV22_DESIGN.md` §6.
- ~~The vault's confidential residual cannot be withdrawn, so a confidential
  quote is settleable but not terminable.~~ **Closed 2026-08-12.**
  `withdraw_confidential_escrow` recovers the residual, empties the balance
  ciphertext and leaves the vault closable; both vaults and the quote then close
  and all rent is recovered.
- ~~`cancel_quote` and `reclaim_escrow` are untested against a prepared
  confidential vault.~~ **Closed 2026-08-12** by the terminal-route audit
  (`docs/TERMINAL_ROUTES.md`), which also found and fixed a real defect:
  `reclaim_escrow` on a prepared vault used to fail with a raw Token-2022 error
  naming neither cause nor remedy, and it was reachable by an ordinary buyer
  following an ordinary expiry. It now refuses first with
  `ConfidentialBalanceMustBeWithdrawnFirst`, whose message names the instruction
  to call.

### What is still open on the confidential path

- **A stalled buyer leaves the quote account open.** `withdraw_confidential_escrow`
  needs proofs only the holder of the vault's ElGamal secret can produce — that
  is the buyer, and nobody else. A buyer who never withdraws strands their own
  residual *and* leaves the seller's quote rent unrecovered. **There is no
  permissionless crank and there cannot be one:** a permissionless withdrawal
  would require someone other than the buyer to produce a proof about the buyer's
  balance, which is the same as saying the balance is not confidential. This is
  the one place where one party's inaction imposes a cost on the other. Recorded,
  not solved — `docs/TERMINAL_ROUTES.md` §4.
- **A buyer who loses their confidential keys cannot recover the residual.**
  Unmitigated by design rather than oversight: an administrator-held recovery
  path would recreate exactly the custody the protocol exists to remove.
  `docs/PRIVACY_MODEL.md` §4.
- **The compute margin is thin, and it is a range.** `settle_confidential`
  measured **115,243–197,741 CU** across runs of *identical* code —
  the same `find_program_address` bump-miss spread that gives `settle_public` its
  86,413–176,382 range. Worst observed leaves **2,259 CU** against the 200,000
  default, so an explicit `SetComputeUnitLimit` is **mandatory, not advisory**,
  and anything added to `settle_confidential` must be re-measured rather than
  reasoned about.
- **No auditor key.** The Token-2022 mint supports `auditor_elgamal_pubkey` and
  the proof generation path accepts one; Veil sets it to `None`. Enabling it
  means **the auditor can decrypt every amount on that mint** — a capability, not
  a monitoring convenience.
- **No dual-leg confidentiality.** The bond leg is public by design: the hook
  enforces eligibility on the bond, and a confidential bond would defeat it.
- **No per-trade confidential keys.** One key per wallet, because the
  CLI-compatible derivation this project verified against hardcodes an empty
  public seed. The SDK imposes no such convention, so per-trade keying is a
  one-line change once Veil owns its own client. Future work, not a claim.

The privacy claim is exactly the one `docs/PRIVACY_MODEL.md` makes and no more:
the **cash amount** is hidden, and §5 of that document lists everything that
remains public — including the honest admission that for a liquid instrument, a
public bond quantity plus a known market price bounds the hidden price, which
makes the confidentiality **weak in practice however strong the cryptography is**.

---

## The main product walkthrough is simulated

The main `apps/web` dashboard is a **deterministic in-memory walkthrough** and
labels every simulated screen `Simulated UI`. The separate `/devnet` route is a
connected client for the minimal public-devnet baseline program only; it does
not expose the repository's confidential Token-2022 lifecycle. Stated precisely:

- **Discovery is not shipped.** Dormant implementation files remain temporarily
  to avoid a risky deletion before the event, but every `/market/**` URL redirects
  to Create settlement and no visible route, action or search result exposes it.
- **The demo adapter never fabricates a transaction signature.** Where a real
  adapter would return one it returns nothing, and the screen says the step was
  simulated. There is not one fake signature in the codebase.
- **A real adapter never falls back to fixtures.** The local-validator adapter
  returns `unavailable` with the reason rather than borrowing demo data.

---

## Neither confidential Veil program has been deployed to a public cluster

Every validator used anywhere in this repository is local, isolated, on its own
ports and ledger, started and stopped by its own script. Token-2022 is *read*
from devnet at genesis via `--clone-upgradeable-program`; **no transaction is
ever sent to a public cluster**, and the settlement artifact records
`public_cluster_deployment: false`. The separate minimal baseline program has
been deployed to devnet and can be operated through `/devnet`; it is not either
of the confidential programs discussed in this section.

One consequence surfaced during the M4 CPI spike and still applies to any future
deployment: Agave 4.1.2 **refuses to load an sbpf v0 executable** — *"Detected
sbpf_version required by the executable which are not enabled"* — and v0 is what
`cargo build-sbf` still defaults to, including under the 3.1.10 toolchain Anchor
pins. The 3.1.10 platform-tools (v1.52) have no `sbpfv3-solana-solana` target at
all. The integrated settlement script therefore builds `--arch v3` with the
**4.1.2** toolchain into `target/deploy-v3`, deliberately leaving the v0
artifacts in `target/deploy` alone because LiteSVM 0.10 rejects v3 and the
workspace suite would collapse from 188 passing tests to about 14.

`anchor build` still produces v0. A devnet deployment would use the v3 path.

---

## No independent audit, and automated scanning is not one

`scripts/secret-scan.sh` runs identically locally and in CI and checks five
classes of accident. It is **a control against mistakes, not an audit**, and it
says nothing about the correctness of the cryptographic binding, the soundness of
the invariants, or the safety of the dependency tree. No professional review of
any kind has taken place. `cargo audit` and `cargo deny` have **not** been run as
part of this milestone, so no claim is made here about the advisory status of the
dependencies.

## A correction worth remembering

From M0 until 2026-08-10 this repo asserted the ZK program had been "re-enabled
devnet 2026-04/05, mainnet 2026-06", sourced from GitHub issue comments and never
checked against a cluster. The conclusion happened to be right; the method was
not. During the Phase A probe the *opposite* error nearly replaced it — feature
accounts read enable → disable → never-re-enabled on every cluster, which would
have produced a confident and wrong NO-GO. Only invoking the program settled it.
