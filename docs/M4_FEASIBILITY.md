# M4 Phase A — Confidential Transfer Capability Probe

**Date:** 2026-08-10 (rev 2, after independent audit of `7dcfaa4`)
**Verdict: NO-GO pending one unresolved question.** The lifecycle now runs end to
end (10/10 transactions, public side reconciles exactly), but the confidential
transfer transaction shows **no ZK ElGamal invocation**, which is inconsistent
with genuine proof verification. See §6a. Phase B remains not started.
**Phase B and C not started.** See §7.

---

## 1. Headline finding

The ZK ElGamal Proof program (`ZkE1Gama1Proof11111111111111111111111111111`) is a
**live, registered builtin on devnet today** and executes instructions.

This was established by *invoking it*, not by reading documentation, GitHub
issues or feature-gate accounts — all three of which were misleading, in
different directions.

## 2. Two wrong answers this probe caught

**Wrong answer #1 — the one already committed to this repo.** Since M0, the docs
claimed the program was "re-enabled devnet 2026-04/05, mainnet 2026-06", sourced
from comments on `solana-program/token-2022#657`. That was never verified
against a cluster. It has now been corrected everywhere it appeared.

**Wrong answer #2 — nearly committed during this probe.** Reading the feature
accounts suggests the program is *disabled everywhere*:

| Feature | ID | devnet | testnet | mainnet-beta |
|---|---|---|---|---|
| `zk_elgamal_proof_program_enabled` | `zkhiy5oLowR7HY4zogXjCjeMXyruLqBwSWH21qcFtnv` | activated slot 346,032,000 | activated 302,924,256 | activated 315,792,000 |
| `disable_zk_elgamal_proof_program` | `zkdoVwnSFnSLtGJG7irJPEYUpmb4i7sGMGcnN6T9rnC` | **activated 388,368,000** | activated 340,508,256 | activated 347,760,000 |
| `reenable_zk_elgamal_proof_program` | `zkesAyFB19sTkX8i9ReoKaMNDA4YNTPYJpZKPDt7FMW` | **account absent** | absent | absent |

Read naively — enable, then disable, never re-enabled — that says NO-GO on every
cluster. **It is wrong.** The program runs. Devnet runs Agave 4.2.0-rc.0 while
the feature-set crate consulted was 3.1.14; whatever the mechanism (feature
retirement, or gating logic changed in 4.x), *the historical feature accounts no
longer describe the runtime's behaviour.*

**Neither is `executable: true` on the program account evidence.** Devnet shows
`Executable: true, Owner: NativeLoader` for this program — and would do so
whether or not the builtin were registered.

**Only invocation is evidence.**

## 3. The probe that settles it

A transaction invoking the program with one byte of invalid data, simulated
(`sigVerify: false`, `replaceRecentBlockhash: true`) — nothing signed, nothing
sent, no funds moved.

```
Program ZkE1Gama1Proof11111111111111111111111111111 invoke [1]
Program ZkE1Gama1Proof11111111111111111111111111111 failed: invalid instruction data
err: {"InstructionError": [0, "InvalidInstructionData"]}
```

A registered builtin logs `invoke [1]` and rejects the payload itself. An
unregistered one returns `UnsupportedProgramId` with no invoke line at all. A
control invoking the Memo program in the same shape succeeded, confirming the
harness itself is sound.

Reproduce (read-only, needs no funds):

```bash
python3 scripts/zk-capability-probe.py https://api.devnet.solana.com <any-funded-devnet-address>
```

The same probe runs as a workspace test against LiteSVM
(`tests/confidential/zk_probe.rs`) and produces byte-identical logs, so the local
environment and devnet agree.

## 4. Environment / version matrix

| Component | Version | How established |
|---|---|---|
| devnet cluster | Agave **4.2.0-rc.0** | `solana cluster-version` |
| devnet genesis | `EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG` | `solana genesis-hash` |
| devnet slot at probe | 482,683,082 – 482,684,167 | `solana slot` |
| ZK ElGamal Proof program | `ZkE1Gama1Proof11111111111111111111111111111`, NativeLoader builtin, **invocable** | invocation probe |
| Token-2022 | `TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb`, BPFLoaderUpgradeable | `solana account` |
| spl-token CLI (**default PATH**) | **5.5.0** | see §4a |
| spl-token CLI (pinned for Phase A) | **5.6.1** | see §4a |
| Build toolchain | Solana 3.1.10 / platform-tools 1.52 / rustc 1.89.0 | unchanged from M0 |
| solana-test-validator (**default PATH**) | **3.1.10** | see §4a |
| solana-test-validator (pinned for Phase A) | **4.1.2** | see §4a |
| Anchor | 1.1.2 | unchanged |
| LiteSVM | 0.10.0 + `precompiles` feature | `tests/Cargo.toml` |
| ZK builtin locally | registered and invocable | `tests/confidential/zk_probe.rs` |

## 4a. Tool versions — corrected

An independent audit found the versions recorded in rev 1 did not match what a
fresh shell resolves. **The audit was right.** Rev 1 quoted versions produced by
commands where I had prepended a non-default release directory to `PATH` without
saying so.

`~/.local/share/solana/install/active_release` → `releases/3.1.10/solana-release`,
so **a fresh login shell resolves 3.1.10**:

| Binary | Default-PATH resolution | Version | Also installed |
|---|---|---|---|
| `solana` | `~/.local/share/solana/install/active_release/bin/solana` | 3.1.10 | 4.1.2 |
| `solana-test-validator` | `.../active_release/bin/solana-test-validator` | 3.1.10 | 4.1.2 |
| `spl-token` | `.../active_release/bin/spl-token` | **5.5.0** | **5.6.1** |

Absolute paths: `~/.local/share/solana/install/releases/{3.1.10,4.1.2}/solana-release/bin/`.
Both installed by the Anza release installer; 3.1.10 was pulled in automatically
by Anchor 1.1.2's toolchain management (see MASTER_SPEC §10), which is why it
became `active_release`.

**Pinned for Phase A: the 4.1.2 release directory** — `solana-test-validator
4.1.2` and `spl-token-cli 5.6.1`. Reasons: devnet runs Agave 4.2.0-rc.0, so 4.1.2
is far closer than 3.1.10; and 5.6.1 is the newer confidential-transfer client.
The **build** toolchain stays 3.1.10 (Anchor owns it) — build and runtime are
separate concerns, as MASTER_SPEC §10 already records.

Every Phase A command must therefore be prefixed:

```bash
export PATH="$HOME/.local/share/solana/install/releases/4.1.2/solana-release/bin:$PATH"
```

Scripts in `scripts/` take an RPC URL argument and do not depend on PATH ordering.

## 4b. Probe discrepancy — root cause and fix

The audit reported `scripts/zk-capability-probe.py` returning `AccountNotFound`
with no invocation logs against a **funded** local-validator account, while
confidential mint creation succeeded on that same validator. Reproduced exactly.

**Cause: a commitment race, not a serialization or program problem.**
`simulateTransaction` defaults to `finalized`. Probing immediately after an
airdrop means the fee payer is not yet finalized, so the *fee payer* is missing —
and the simulation reports `AccountNotFound`, which is indistinguishable from
"the program does not exist". On devnet the fee payer was harvested from an old
finalized block, so the bug never appeared there.

Proven by differential test: with the same script and payer, invoking the
**System program** (certainly present) also returned `AccountNotFound`; once the
payer finalized, both System and ZK ElGamal returned
`InvalidInstructionData` with `invoke [1]` logs.

**Fix** (in `scripts/zk-capability-probe.py`): pin `commitment: processed` on the
simulation, and pre-check the fee payer with `getAccountInfo` so a missing payer
reports itself instead of masquerading as a missing program. **Regression check:**
fresh keypair → airdrop → probe immediately, which previously failed, now returns
`REGISTERED and invocable` and exit code 0. The script exits 1 for "not
registered" and 2 for "payer not visible", so the three outcomes are distinct.

## 4c. Evidence tiers — kept separate

Rev 1 implied LiteSVM proved stock-validator behaviour. It did not; they were
never separately exercised. They have now been, and are reported separately:

| Environment | ZK ElGamal registered? | How established |
|---|---|---|
| **devnet** (Agave 4.2.0-rc.0) | **Yes** | `simulateTransaction` invocation, `invoke [1]` + `InvalidInstructionData` |
| **stock `solana-test-validator` 4.1.2** | **Yes** | program account present + executable; invocation probe |
| **stock `solana-test-validator` 3.1.10** | **Yes** | program account present + executable |
| **LiteSVM 0.10** | **Yes** | invocation probe, `tests/confidential/zk_probe.rs` |

An earlier run reported the builtin ABSENT on both validators. That was wrong:
the validators never started, because `--rpc-port` does not move the **gossip**
port and port 8000 was already in use on this machine. Fixed by passing
`--gossip-port`, `--faucet-port` and `--dynamic-port-range`. Worth recording
because "validator failed to start" and "feature not present" produce the same
CLI output.

## 5a. Lifecycle — EXECUTED (rev 3)

`scripts/run-m4-confidential-lifecycle.sh` runs the full lifecycle on an isolated
stock `solana-test-validator 4.1.2` with ephemeral gitignored keys and ledger.
All 10 transactions succeed. Artifact: `artifacts/m4-local-lifecycle.json`.

**Local-validator evidence only. Signatures are ephemeral — they exist in a
throwaway ledger and are not devnet evidence.**

| # | stage | bytes | CU | fee | top-level programs |
|---|---|---|---|---|---|
| 1 | setup | 494 | 2,959 | 10,000 | System, Token-2022 |
| 2 | setup | 304 | 18,346 | 5,000 | Associated Token |
| 3 | setup | 336 | 18,447 | 5,000 | Associated Token |
| 4 | setup | 448 | 5,062 | 5,000 | Token-2022, **ZK ElGamal** |
| 5 | setup | 448 | 5,062 | 5,000 | Token-2022, **ZK ElGamal** |
| 6 | setup | 246 | 1,557 | 5,000 | Token-2022 |
| 7 | deposit | 247 | 9,961 | 5,000 | Token-2022 |
| 8 | apply | 249 | 8,021 | 5,000 | Token-2022 |
| 9 | **transfer** | **538** | **14,708** | 5,000 | Token-2022 **only** |
| 10 | apply | 249 | 8,021 | 5,000 | Token-2022 |

Public reconciliation is exact: supply 1000.000000; sender public 400.000000
after depositing 600.000000; recipient public 0.000000 — so the 125.250000 did
not move publicly. Both accounts show `Actual Pending Balance Credit Counter: 1`,
consistent with one confidential credit each (sender's deposit, recipient's
transfer). Confidential balances are stored as ElGamal ciphertexts plus an
AES-encrypted "decryptable available balance"; `spl-token display` prints them
encrypted, and 5.6.1 exposes no decrypt subcommand, so **plaintext confidential
balances were not independently verified**.

### A required correction to the environment

The validator's *bundled* Token-2022 rejected
`ConfidentialTransferInstruction::Deposit` with `InvalidInstructionData` against
spl-token-cli 5.6.1 — an on-chain program older than the client speaks. Fixed by
starting the validator with `--clone-upgradeable-program TokenzQd… --url
https://api.devnet.solana.com`, which runs **devnet's actual Token-2022**. This
makes the local evidence directly relevant to devnet. Read-only fetch at genesis;
nothing is sent to devnet.

## 6a. THE OPEN QUESTION — why this is NO-GO

Steps 4 and 5 (`configure-confidential-transfer-account`) invoke the ZK ElGamal
program, as expected for a PubkeyValidity proof. **Step 9, the confidential
transfer, does not.**

A Token-2022 confidential transfer requires three proofs — ciphertext equality,
grouped ciphertext validity, and a batched range proof. Verifying those costs on
the order of 100k+ compute units, and inline proof data alone would exceed 538
bytes. Observed: 538 bytes, 14,708 CU, Token-2022 as the only invoked program,
one signature.

Three readings, none yet confirmed:

1. Token-2022 verifies these proofs via **curve25519 syscalls** rather than CPI
   to the ZK program — plausible, but does not explain the compute figure.
2. The CLI silently degraded to a non-confidential path — contradicted by the
   recipient's public balance staying 0 and the credit counter incrementing.
3. The measurement is wrong: the CLI sent more transactions than it printed, and
   the harness captured only the last signature.

**Reading 3 is the most likely and is the first thing to check** — by enumerating
every transaction in the ledger for the slot range, rather than trusting the
CLI's printed output.

Until this is resolved, the claim "real ZK verification occurred in the transfer"
is **not supported by the evidence**, and no size/compute headroom figure derived
from step 9 can be trusted for Phase B's atomicity design. That is precisely the
number Phase B needs, so Phase B stays closed.

## 5. What is NOT yet proven — the reason Phase A is incomplete

The full lifecycle demanded by Phase A step 4 has **not** been executed:

- create a confidential-transfer-enabled mock VUSD mint
- configure sender/recipient confidential accounts
- deposit, apply pending balance, confidential transfer, apply, decrypt, reconcile
- close proof/context accounts and recover rent
- record signatures, compute, sizes, rent

**Original blocker (devnet faucet) is no longer the constraint.** The audit
correctly established that a local validator with ephemeral faucet SOL is
sufficient, and that has now been confirmed here: a stock 4.1.2 validator starts,
funds ephemeral keys, and carries an invocable ZK ElGamal builtin.

**Current status: the lifecycle simply has not been run yet.** Nothing blocks it
technically. It was not completed in this pass, so no measurements exist.

Devnet remains unfunded (`8iGUm4mw1fgxCPvMaojum4TVivk3u43YNEFv4pQw3Zui`, 0 SOL,
faucet IP rate-limited), which only means devnet *signatures* are unavailable —
the lifecycle itself does not need them.

## 6. Compute / size / rent measurements

**None recorded.** They require the lifecycle in §5. No numbers are given rather
than estimated ones — an estimate here would be indistinguishable from a
measurement in the final report, which is exactly the failure mode this gate
exists to prevent.

## 7. Verdict

**CONDITIONAL GO on capability. Phase A INCOMPLETE. Not proceeding to Phase B or C.**

Unchanged by this revision. The two audit discrepancies are resolved — versions
corrected and pinned, probe root-caused and fixed — but neither of them was the
thing gating Phase B. That gate is the lifecycle measurement, and it is still
missing.

- The runtime primitive M4 depends on is **available and executing on devnet**.
  The single largest risk (R2, open since M0) is resolved in the favourable
  direction.
- The lifecycle proof is unfinished, so the feasibility question — transaction
  sizes, compute budget, proof-context rent, and whether two legs fit one atomic
  transaction — remains **unanswered**.

Phase B's privacy threat model and Phase C's implementation are gated on those
measurements. Starting them now would mean designing against guessed numbers.

## 8. To unblock

1. Fund `8iGUm4mw1fgxCPvMaojum4TVivk3u43YNEFv4pQw3Zui` on **devnet** with ~2 SOL
   (free; via https://faucet.solana.com or `solana airdrop 2 --url devnet` from an
   un-rate-limited network), then re-run the lifecycle.
2. Alternatively run the lifecycle against a local `solana-test-validator`, whose
   default feature set registers the builtin — confirmed equivalent by the
   LiteSVM probe. This yields real ZK verification but no devnet signatures.

Both keep secrets in the gitignored `.keys/`; no key material appears in this
document, any log, or any commit.
