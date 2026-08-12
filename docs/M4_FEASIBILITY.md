# M4 Phase A — Confidential Settlement Feasibility

> **Historical feasibility record.** This document records the evidence that
> justified building Phase B. Its projected three-context layout and statements
> about a not-yet-written instruction are not the current project status.
> `settle_confidential` now exists, adds the fourth INV-22 amount-binding context,
> serializes to 977 bytes and has executed end to end on an isolated validator.
> Current evidence: `artifacts/m4-integrated-settlement.json`,
> `docs/INV22_DESIGN.md` and `docs/SECURITY_INVARIANTS.md`.

**Rev 5 · 2026-08-11.** Supersedes revs 1–4 entirely. Earlier verdicts were
rewritten rather than layered; where a previous revision was wrong, this one says
so and says why.

**Verdict: GO for Phase B.**

Every Phase A condition is now met by direct measurement:

| Condition | Rev 4 | Rev 5 |
|---|---|---|
| ZK ElGamal proof program invocable | ✅ | ✅ |
| Lifecycle executes end to end | ✅ | ✅ |
| Every transaction captured and classified | ✅ | ✅ |
| **Confidential balances independently decrypted** | ❌ **blocker** | ✅ **decrypted** |
| Proof contexts survive preparation → settlement | untested | ✅ measured |
| Final transfer constructible independently of the CLI | untested | ✅ accepted |
| Replay behaviour before / after context closure | untested | ✅ both rejected |
| Confidential transfer via CPI | untested | ✅ accepted |
| PDA (program-signed) source authority — INV-14 | untested | ✅ **no delegate needed** |
| Realistic Veil transaction actually serialized | ❌ invalid arithmetic | ✅ 944 B legacy / 701 B v0 |

---

## 1. How to read this document

Four kinds of statement appear here, and they are labelled throughout:

- **Measured** — observed on a running validator or in LiteSVM, recorded in an
  artifact under `artifacts/`.
- **Decrypted** — a confidential plaintext recovered with the owner's key and
  cross-checked against the on-chain ElGamal ciphertext.
- **Test-environment observation** — true of the local validator with devnet's
  Token-2022 cloned in; not automatically true of devnet or mainnet.
- **Projection** — arithmetic over measured inputs for a component that does not
  exist yet (`settle_confidential`). Never stated as a result.

## 2. Reproduce

```bash
bash scripts/run-m4-confidential-lifecycle.sh
```

```bash
bash scripts/run-m4-context-replay.sh
```

```bash
bash scripts/run-m4-cpi-spike.sh
```

Each is isolated and ephemeral: its own ledger under `.localnet/`, its own
ephemeral keys under `.keys/`, its own project-local CLI config, its own ports
with a free-port precheck, and a trap that stops only the validator it started.
No devnet, no mainnet, no real funds, no secret material printed.

Artifacts: `artifacts/m4-run1.json`, `m4-run2.json`,
`m4-run1-confidential.json`, `m4-run2-confidential.json`,
`m4-context-replay.json`, `m4-cpi-spike.json`.

## 3. Capability

**Measured.** The ZK ElGamal Proof program is a live, registered builtin.
Established by **invoking it**, not by reading docs, issue trackers or feature
accounts — all three were misleading.

| Environment | Registered? | Evidence |
|---|---|---|
| **devnet** (Agave 4.2.0-rc.0) | Yes | `simulateTransaction`: `invoke [1]` + `InvalidInstructionData` |
| **stock `solana-test-validator` 4.1.2** | Yes | account present + invocation probe |
| **stock `solana-test-validator` 3.1.10** | Yes | account present |
| **LiteSVM 0.10** | Yes | invocation probe, `tests/confidential/zk_probe.rs` |

Traps recorded so nobody repeats them: `executable: true` is set regardless;
feature accounts read enable → disable → *never re-enabled* on every cluster yet
the program runs; and "validator failed to start" produces the same CLI output as
"feature absent" (`--rpc-port` does not move the **gossip** port).

## 4. Pinned toolchain

`active_release` → 3.1.10, so a fresh shell resolves 3.1.10 / spl-token 5.5.0.
**Phase A pins the 4.1.2 release directory by absolute path**; ambient PATH is
never consulted.

| Binary | Pinned | Default-PATH |
|---|---|---|
| `solana`, `solana-test-validator` | 4.1.2 | 3.1.10 |
| `spl-token` | **5.6.1** | 5.5.0 |

**Token-2022 is cloned from devnet at genesis** (`--clone-upgradeable-program`).
The validator's bundled build rejected `ConfidentialTransferInstruction::Deposit`
with `InvalidInstructionData` against CLI 5.6.1 — an on-chain program older than
the client speaks. Cloning also makes this evidence directly relevant to devnet.

---

## 5. The decryption blocker, and its actual cause

This was the one unmet condition in rev 4. It is resolved.

### What was wrong

Both earlier attempts failed for reasons that were *diagnosed in the right area
and wrong in the specifics*.

**Attempt 1** used `solana-zk-sdk 4.0.0` and probed four candidate "public
seeds". All four failed. The write-up concluded the seed convention was unknown.

**Attempt 2** pinned the exact family `spl-token-cli 5.6.1` uses
(`solana-zk-sdk =7.0.1`, `solana-zk-sdk-pod =0.1.2`,
`spl-token-2022-interface =3.0.0`) and found a genuine **KDF migration**:
`solana-zk-sdk` used to derive with a non-standard `Truncate-128(SHA3-512(..))`;
in 7.0.1 those constructors are renamed `*_new_from_signer_legacy` and
deprecated, and the current derivation is **HKDF-SHA512** via
`encryption::derivation::derive_confidential_keys`. That finding was correct.

But attempt 2 kept passing **the token-account address** as the public seed, and
asserted in a code comment that the CLI binds derivation to that address. **That
assertion was false**, and it is the reason the corrected KDF still did not
reproduce the on-chain `elgamal_pubkey`.

### The correct derivation

`spl-token-cli 5.6.1` derives from the **`--owner` signer** and a **hardcoded
empty public seed**. Verified by reading the published crate source, not
inferred:

| Call site | Command |
|---|---|
| `src/command.rs:4193` | `Transfer --confidential` |
| `src/command.rs:4866` | `ConfigureConfidentialTransferAccount` |
| `src/command.rs:4952` | `WithdrawConfidentialTokens` |
| `src/command.rs:4994` | `ApplyPendingBalance` / `DepositConfidentialTokens` |

Every one of them is literally:

```rust
// NOTE:: Seed bytes are hardcoded to be empty bytes for now. They will be
// updated once custom ElGamal and AES keys are supported.
let (elgamal_keypair, aes_key) = derive_confidential_keys(&*owner_signer, b"").unwrap();
```

`solana_zk_sdk::encryption::derivation` documents `public_seed` as
caller-controlled and granularity-agnostic and enforces **no** convention, so the
convention can only be read off the writing client. With an empty seed the
canonical signing message reduces to the bare protocol salt,
`b"solana-conf-bal/v1"` — asserted in
`tools/m4-balance-verifier/tests/derivation.rs`.

### Measured outcome

**Decrypted.** Against real ciphertexts written by `spl-token-cli 5.6.1`:

| derivation | public seed | reproduces stored `elgamal_pubkey`? |
|---|---|---|
| **HKDF-SHA512** | **empty** | **yes** |
| HKDF-SHA512 | token-account address | no |
| HKDF-SHA512 | owner address | no |
| legacy SHA3-512 | empty | no |
| legacy SHA3-512 | token-account address | no |

## 6. The confidential balances, decrypted

**Decrypted.** Two clean runs, identical results. `artifacts/m4-run1-confidential.json`,
`artifacts/m4-run2-confidential.json`.

| account | confidential (AES) | confidential (ElGamal) | public |
|---|---|---|---|
| sender, after deposit | **600.000000** | 600.000000 | 400.000000 |
| sender, final | **474.750000** | 474.750000 | 400.000000 |
| recipient, final | **125.250000** | 125.250000 | 0.000000 |
| total supply | — | — | **1000.000000** |

Also asserted for every account: pending low and high balances are zero after
application; expected and actual pending credit counters are equal; the account
is approved; and the derived ElGamal public key equals the stored one — **checked
before** any decryption, so a plausible-looking plaintext cannot pass for an
account it does not belong to.

**Two independent decryptions per balance.** The AES
`decryptable_available_balance` is a *client-written cache* — a buggy or hostile
client could put anything there. So the verifier also decrypts the ElGamal
`available_balance`, which is the ciphertext the **program** operates on, and
requires the two to agree. All six agree.

Reconciliation, asserted by the lifecycle script and again in
`tests/confidential/artifacts.rs`:

```
600.000000 = 474.750000 + 125.250000          confidential side conserved
400.000000 + 0 + 600.000000 = 1000.000000     public + confidential = supply
```

### Negative controls

All pass in both runs, and again as unit tests in the verifier crate:

| control | result |
|---|---|
| wrong signer | rejected |
| incorrect non-empty seed (including the token-account address) | rejected |
| altered **AES** ciphertext | rejected |
| altered **ElGamal** ciphertext | rejected |
| sender's key against the recipient's account | rejected |
| malformed snapshot | rejected |
| account provisioned with the legacy KDF | **refused, not silently accepted** |

One control was wrong when first written, and its own test caught it: flipping
the **last byte** of a Token-2022 snapshot corrupts
`actual_pending_balance_credit_counter`, not any ciphertext, so the balance still
decrypts and the "control" tested nothing. The controls now corrupt the named
ciphertext field, and `last_byte_flip_does_not_touch_any_ciphertext` is pinned as
a test so the weaker version cannot come back.

**No secret material is printed, returned or serialised anywhere.** Output is
public addresses, plaintext amounts and booleans.

---

## 7. Transaction classification

**Measured**, asserted as a hard gate by the lifecycle script — if the CLI's plan
changes, the run fails rather than quietly reporting different numbers.

`spl-token transfer --confidential` is **8 transactions**, not one:

| # | bytes | CU | fee | programs | role |
|---|---|---|---|---|---|
| 1 | 319 | 150 | 10,000 | System | allocate a context account |
| 2 | 678 | 6,550 | 10,000 | System, **ZK** | create + verify context |
| 3 | 902 | 16,550 | 10,000 | System, **ZK** | create + verify context |
| 4 | 1,205 | **200,000** | 5,000 | **ZK** | verify range proof (compute-capped) |
| 5 | **538** | **14,708** | 5,000 | **Token-2022** | **the transfer — consumes all three contexts** |
| 6–8 | 237 each | 3,300 each | 5,000 each | **ZK** | close context |

Grouped, and **never conflated** — cleanup runs *after* settlement and must not
be charged to preparation:

| category | txs | bytes | CU | fees | created | closed | rent funded | rent recovered |
|---|---|---|---|---|---|---|---|---|
| **1 pre-transfer proof/context** | 4 | 3,104 | 223,250 | 35,000 | 3 | 0 | 8,539,920 | 0 |
| **2 final confidential transfer** | 1 | **538** | **14,708** | 5,000 | 0 | 0 | 0 | 0 |
| **3 post-transfer cleanup** | 3 | 711 | 9,900 | 15,000 | 0 | 3 | 0 | 8,539,920 |

**Rent is fully recovered.** The final transfer carries **8 accounts, 3
writable**, and those 8 include all three proof contexts.

Whole lifecycle: **19 transactions**, 8 invoking the ZK program, 115,000 lamports
in fees. Both clean runs agree exactly.

> A note on how one earlier count went wrong. A run once reported 20
> transactions where the lifecycle has 19. The extra one was a **faucet airdrop**
> that landed inside the first step's capture window. `sender` is in the
> collector's "interesting" set, so no after-the-fact account filter can exclude
> it — the fix had to be the window boundary, and the script now waits for the
> slot to advance past the airdrops before any step opens its window.

---

## 8. Proof-context survival, independent construction, and replay

**Measured.** `scripts/run-m4-context-replay.sh` → `artifacts/m4-context-replay.json`.

The probe prepares the three contexts, **stops**, lets slots pass with unrelated
successful traffic, then builds and submits the final transfer itself.

### Contexts recorded before settlement

| context | proof type | owner | authority | rent | data |
|---|---|---|---|---|---|
| equality | 3 | ZK program | the sender (chosen by us) | 2,011,440 | 161 B |
| ciphertext validity | 12 | ZK program | the sender | 3,570,480 | 385 B |
| range | 7 | ZK program | the sender | 2,958,000 | 297 B |

### Findings

| question | answer |
|---|---|
| Do the contexts survive to a later transaction? | **Yes** — byte-identical after 10 slots and 5 unrelated transactions |
| Can the final transfer be built independently of the CLI? | **Yes** — 1 instruction, 7 instruction accounts, 169 B of data, **538 B / 8 accounts / 3 writable / 14,708 CU** — the same shape the CLI produces |
| Are the contexts consumed by a successful transfer? | **No** — still byte-identical afterwards; they are passed **read-only and non-signer** |
| Replay **before** closure | **Rejected**: `ConfidentialTransferBalanceMismatch` (`0x1b`, "Error: Balance mismatch"). No balance moved. |
| Replay **after** closure | **Rejected**: `IncorrectProgramId`. No balance moved. |
| Is rent fully recovered on close? | **Yes** — 8,539,920 funded, 8,539,920 recovered |

### Which mechanism actually prevents reuse

The four candidates, decided by evidence rather than inference:

- **Successful transfer makes the contexts unusable** — **false**. The contexts
  are byte-identical after the transfer and are passed read-only.
- **Source-state change provides replay resistance** — **true, and this is the
  mechanism.** The equality proof context commits to the source account's
  available-balance ciphertext at proof time. The first transfer replaces that
  ciphertext, so the second submission fails the balance check.
- **Context authority prevents reuse** — **false**. The authority governs
  *closure*, not consumption; the transfer does not require it to sign.
- **Explicit closure is the only thing preventing reuse** — **false**. Replay is
  already rejected while the contexts are open. Closure changes the *error*
  (`IncorrectProgramId` instead of a balance mismatch) and reclaims the rent.

**Consequence for Veil.** Replay safety here comes from the source state, exactly
as it does for `settle_public`, where INV-06 relies on the quote's status
machine. It does **not** come from proof-context lifetime, so Veil cannot treat
"the contexts still exist" as a safety property — and does not need to.

---

## 9. CPI feasibility, and the INV-14 question

**Measured.** `scripts/run-m4-cpi-spike.sh` → `artifacts/m4-cpi-spike.json`.
The wrapper is `tools/m4-cpi-spike`, a throwaway passthrough program that
forwards one instruction and signs for one PDA. **`veil-settlement` was not
touched, rebuilt or deployed.**

| | top-level (no CPI) | **A**: CPI, EOA authority | **B**: CPI, **PDA authority** |
|---|---|---|---|
| accepted | yes | **yes** | **yes** |
| serialized bytes | 538 | 574 | **606** |
| accounts / writable | 8 / 3 | 9 / 3 | **10 / 3** |
| signers | 1 | 1 | **1** |
| compute units | 14,708 | 19,410 | **19,418** |

**A program-signed PDA is sufficient as the confidential-transfer source
authority. No delegate is required.** Phase B walked a PDA-owned confidential
account through its entire life by CPI — `reallocate` → `configure_account`
(with a pubkey-validity proof context) → `deposit` → `apply_pending_balance` →
`transfer` — and every step was accepted with the PDA signing via
`invoke_signed`.

**INV-14 (no hidden custody) survives intact.** Veil's escrow model — tokens held
in `PDA(["vault", quote, mint])` with the quote PDA as token authority, and no
open-ended delegate — is compatible with a confidential cash leg. Nothing in this
milestone weakens the invariant.

Two things this does **not** settle, both flagged as open:

1. **Who holds the vault's ElGamal and AES keys.** A PDA has no secret key, so it
   cannot derive confidential keys from a signature. The spike used a throwaway
   custodian keypair. This is a *confidentiality-key custody* question, distinct
   from the *token custody* question INV-14 governs, and it is the central Phase B
   design problem. It is not answered here and must not be treated as answered.
2. **The reallocate step.** An ATA is created at base size; `ConfigureAccount`
   rejects it with `InvalidAccountData` until the confidential-transfer extension
   has room. The CLI does this silently as the first of the two transactions it
   sends for `configure-confidential-transfer-account`. Easy to miss when
   reproducing the flow by hand — it cost one failed spike run.

---

## 10. Does a confidential cash leg fit? — serialized, not estimated

Rev 4 said "538 bytes used, so **694 bytes** of headroom". **That arithmetic was
not valid.** It measured a bare `spl-token` confidential transfer, which carries
none of Veil's accounts: no bond leg, no vaults, no quote, no config, no
compliance PDAs. It answered a question nobody was asking.

The replacement is a **serialized transaction**, built in
`tests/confidential/layout.rs` from the *real* `settle_public` account list plus
what the confidential leg adds.

### Accounts in the projected `settle_confidential`

18 instruction accounts, 20 in the transaction:

| # | account | role |
|---|---|---|
| 1 | settler (buyer) | signer, fee payer |
| 2 | config PDA | writable |
| 3 | quote PDA | writable · **also the vault token authority** |
| 4 | bond mint | |
| 5 | cash mint | |
| 6 | bond vault PDA | writable |
| 7 | cash vault PDA | writable · **confidential source** |
| 8 | buyer bond destination | writable |
| 9 | seller cash account | writable · **confidential destination** |
| 10 | Token-2022 program | |
| 11 | registry PDA | compliance |
| 12 | seller/source participant PDA | compliance |
| 13 | buyer/destination participant PDA | compliance |
| 14 | ExtraAccountMetaList | compliance |
| 15 | eligibility-hook program | compliance |
| 16 | equality proof context | confidential |
| 17 | ciphertext validity proof context | confidential |
| 18 | range proof context | confidential |
| + | ComputeBudget program | from the compute-budget instruction |
| + | veil-settlement program | |

Instruction data includes the new decryptable available balance (36 B) and the
two auditor ciphertexts (64 B each), which `settle_confidential` must forward.

### Serialized result

| layout | size | accounts | writable | signers | in lookup table | **margin to 1,232 B** |
|---|---|---|---|---|---|---|
| **legacy** | **944 B** | 20 | 7 | 1 | — | **288 B** |
| **v0 + ALT** | **701 B** | 20 | 7 | 1 | 9 | **531 B** |

**It fits, in both layouts.** The lookup table holds the nine stable or
pre-derivable addresses — config PDA, both mints, Token-2022, the hook program,
the ELAM, the registry and both participant PDAs. The **three proof contexts must
not go in it**: they are created fresh per settlement, and an address has to be
in a lookup table *before* the transaction that uses it.

### Compute

**Measured**, and deliberately reported as a **range**:

| | CU |
|---|---|
| `settle_public` (hooked bond + public cash), 8 samples | **86,413 … 176,382** |
| confidential leg via CPI with a PDA authority (measured) | **19,418** |
| worst-case projection | **~196,000** |
| default limit | 200,000 |
| raisable ceiling | 1,400,000 |

The spread is not noise. Six PDAs are searched with `find_program_address` during
a settlement — `settle_public`'s two vaults, declared with a bare `bump`, plus
the hook's ELAM address check and the registry and two participant PDAs that
Token-2022 resolves from the ELAM seed recipes. Each costs roughly 1,500 CU per
bump attempt, and the canonical bump depends on the addresses, which are random
per fixture. Measured: 1 bump miss → 86,413 CU; 20 misses → 176,382 CU.

**Conclusion: an explicit `SetComputeUnitLimit` is mandatory, not optional** —
its byte cost is already included in the 944 B and 701 B figures above.

**This is also a live finding about the existing public path**, not only about
M4: `settle_public` ships today with no compute-budget instruction, so an
unlucky-but-legal set of addresses can approach the 200,000 default and fail for
a reason unrelated to its logic. Recorded in `docs/LIMITATIONS.md`.

---

## 11. What Phase A did NOT establish

Stated plainly so nothing here is over-read:

- **`settle_confidential` does not exist.** Every layout figure is a projection
  over measured components, not a measurement of Veil code.
- **Who custodies the vault's ElGamal/AES keys is unresolved.** §9.
- **No privacy claim is made.** The threat model — what an observer, an auditor,
  or the counterparty can infer from amounts, timing and the public bond leg — is
  Phase B and is not started.
- **Everything is localnet.** Token-2022 is byte-identical to devnet's because it
  was cloned, which makes the evidence relevant to devnet; it does not make it
  evidence *from* devnet. Neither Veil program has been deployed to any cluster.
- **The bond leg and the cash leg have never run in one transaction.** They have
  been measured separately and added up.
