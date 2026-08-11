# M4 Phase A — Confidential Transfer Feasibility

**Rev 4 · 2026-08-10.** Supersedes revs 1–3 entirely; earlier contradictory
verdicts have been removed rather than layered.

**Verdict: NO-GO — one remaining condition.** The lifecycle executes end to end,
every transaction is captured, the proof-context lifecycle and rent are fully
measured, and two clean runs agree. The unmet condition is **independent
decryption of the confidential balances**: a verifier was built using the
official crates and it does *not* decrypt, for a documented reason. §7.

---

## 1. Capability

The ZK ElGamal Proof program is a live, registered builtin. Established by
**invoking it**, not by reading docs, issue trackers or feature accounts — all
three were misleading here.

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

## 2. Pinned toolchain

`active_release` → 3.1.10, so a fresh shell resolves 3.1.10 / spl-token 5.5.0.
**Phase A pins the 4.1.2 release directory by absolute path**; ambient PATH is
never consulted.

| Binary | Pinned | Default-PATH |
|---|---|---|
| `solana`, `solana-test-validator` | 4.1.2 | 3.1.10 |
| `spl-token` | **5.6.1** | 5.5.0 |

`~/.local/share/solana/install/releases/{3.1.10,4.1.2}/solana-release/bin/`.
Build toolchain stays 3.1.10 (Anchor owns it) — build ≠ runtime.

**Token-2022 is cloned from devnet at genesis** (`--clone-upgradeable-program`).
The validator's bundled build rejected `ConfidentialTransferInstruction::Deposit`
with `InvalidInstructionData` against CLI 5.6.1 — an on-chain program older than
the client speaks. Cloning also makes this evidence directly relevant to devnet.

## 3. Reproduce

```bash
bash scripts/run-m4-confidential-lifecycle.sh
```

Isolated and ephemeral: `.localnet/m4-ledger`, `.keys/m4-local/`, project-local
CLI config, explicit ports with a free-port precheck, and a trap that stops only
the validator it started. No devnet, mainnet or real funds. No secrets printed.

## 4. The confidential transfer is EIGHT transactions, not one

This was the blocker in rev 3. `spl-token` prints one `Signature:` per command —
the last. The collector now enumerates **every block in each command's slot
window**; address histories are a cross-check only.

`spl-token transfer --confidential` submits:

| # | bytes | CU | fee | programs | role |
|---|---|---|---|---|---|
| 1 | 678 | 6,550 | 10,000 | System, **ZK** | create + verify context A |
| 2 | 319 | 150 | 10,000 | System | allocate context account |
| 3 | 902 | 16,550 | 10,000 | System, **ZK** | create + verify context B |
| 4 | 1,205 | **200,000** | 5,000 | **ZK** | verify context C (range proof — compute-capped) |
| 5 | **538** | **14,708** | 5,000 | **Token-2022** | **the transfer — consumes all three contexts** |
| 6 | 237 | 3,300 | 5,000 | **ZK** | close context |
| 7 | 237 | 3,300 | 5,000 | **ZK** | close context |
| 8 | 237 | 3,300 | 5,000 | **ZK** | close context |

So the 538-byte Token-2022 transaction with no ZK invocation is exactly what it
appeared to be once measured properly: **the final transfer consuming
pre-verified proof contexts.** Three contexts, created and verified in separate
transactions, consumed by one Token-2022 instruction, then closed by three
separate ZK transactions.

**Closure is explicit and after the fact, not automatic and not before use.**

## 5. Full lifecycle — 19 transactions

| step | stage | txs | bytes | CU |
|---|---|---|---|---|
| 1 | setup — create mint | 1 | 494 | 2,959 |
| 2–3 | setup — token accounts | 2 | 304, 336 | ~17k each |
| 4 | setup — configure sender (**ZK**) | 2 | 240, 448 | 4,775 + 5,062 |
| 5 | setup — configure recipient (**ZK**) | 2 | 240, 448 | 4,775 + 5,062 |
| 6 | setup — mint 1000.000000 public | 1 | 246 | 1,557 |
| 7 | deposit 600.000000 | 1 | 247 | 9,961 |
| 8 | apply sender pending | 1 | 249 | 8,021 |
| 9 | **confidential transfer 125.250000** | **8** | see §4 | see §4 |
| 10 | apply recipient pending | 1 | 249 | 8,021 |

Total 19 transactions, 8 invoking the ZK program, 115,000 lamports in fees.
Artifact: `artifacts/m4-run1.json`, `artifacts/m4-run2.json` (schema
`veil-dvp/m4-local-lifecycle/2`). Local signatures are **ephemeral**.

## 6. Two clean runs

Ledger, logs and ephemeral keys were removed between runs.

| | run 1 | run 2 |
|---|---|---|
| transactions | 19 | 19 |
| ZK-invoking | 8 | 8 |
| max tx bytes | 1,205 | 1,205 |
| total fees | 115,000 | 115,000 |
| supply / sender public / recipient public | 1000 / 400 / 0 | 1000 / 400 / 0 |

**Permissible nondeterminism observed:** addresses, signatures and slots differ
by construction; ATA-creation compute differed (16,947 vs 18,447 CU); and two
step-9 transactions swapped intra-slot ordering — the same set, ordered
differently. Sizes, fees, counts and reconciliation are identical.

## 7. Why this is still NO-GO

Public reconciliation is exact: supply 1000.000000, sender public 400.000000
after depositing 600.000000, recipient public 0.000000 — the 125.250000 did not
move publicly. Both accounts show pending-credit counter 1.

**But the confidential amounts have not been independently read.** `spl-token`
5.6.1 prints the ElGamal ciphertext and AES-encrypted decryptable balance and
exposes no decrypt subcommand. So 474.750000 / 125.250000 are *inferred* from
the public side and credit counters.

### Attempt 1 — mismatched dependency family (superseded)

`tests/src/bin/m4_verify_balances.rs`,
using only official crates — `solana-zk-sdk 4.0.0` for `AeKey` /
`ElGamalKeypair` derivation and decryption, `spl-token-2022-interface` for
account parsing. No custom cryptography. It never prints or serialises key
material, and it carries negative controls (wrong signer, wrong public seed).

**It does not decrypt, and that is the blocker.** The SPL client derives
per-account keys from the owner's signature over a "public seed". Which bytes
form that seed is a client-side convention the account data does not record, so
the verifier probes candidates and asserts the winner against the on-chain
`elgamal_pubkey` rather than trusting a guess. All four plausible candidates —
token-account address, empty seed, mint address, owner address — fail to produce
a decryptable balance:

```
FATAL: no candidate public seed produced a decryptable balance
```

That diagnosis was right about *there being* skew, and wrong about the mechanism.

### Attempt 2 — exact matching family, and the real KDF story

`tools/m4-balance-verifier/` pins the family `spl-token-cli 5.6.1` uses:
`solana-zk-sdk =7.0.1`, `solana-zk-sdk-pod =0.1.2`,
`spl-token-2022-interface =3.0.0`. It is **excluded from the workspace** so the
on-chain programs stay on the Anchor 1.1.2 family.

Reading that source produced a concrete finding: **there was a KDF migration.**
`solana-zk-sdk` used to derive confidential keys with a non-standard
`Truncate-128(SHA3-512(...))` construction. In 7.0.1 those constructors are
renamed `AeKey::new_from_signer_legacy` / `ElGamalKeypair::new_from_signer_legacy`
and deprecated, and the current derivation is **HKDF-SHA512** via
`encryption::derivation::derive_confidential_keys`
(`solana-zk-sdk-7.0.1/src/encryption/derivation.rs`, see
solana-program/zk-elgamal-proof#35). The 4.0.0 `new_from_signer` used in attempt
1 was the legacy KDF.

So the public-seed convention was never the problem. But **neither derivation
works either**, and the divergence is now precisely located.

### The first point of divergence

The verifier compares the **derived ElGamal public key against the
`elgamal_pubkey` the account itself records**, for both official derivations:

```
DIAGNOSTIC elgamal_match: hkdf=false legacy=false
signer_pubkey=D6vCEK62mqEqi96iFANwNAVViM6yTZk2HCWgM9HXc4PZ
token_account=CLofhkxVwYCh8p433MZtN8ppEyXvxJ5nMTPEGH8R768n
```

Neither reproduces it. The divergence is therefore **upstream of the
ciphertext** — in key derivation, not in the AES layer or the POD conversion.
Ruled out by direct check: the signer is genuinely the account's owner (the
snapshot's owner field equals the on-disk keypair's public key), and the token
account address used as the public seed is the account being decrypted.

What remains untested, and is the next step: read `spl-token-client 0.19.0`'s
actual call path for `configure-confidential-transfer-account` to see what it
passes as the public seed and which derivation helper it calls. The candidates
are that the CLI seeds with something other than the token-account address, or
that it derives from its *default* signer rather than the `--owner` argument.

Until the plaintexts are actually read, 474.750000 / 125.250000 remain
**inferred** from the public side and the credit counters. That inference is
strong — the public side reconciles exactly and the counters are consistent — but
it is not the direct evidence this gate requires.

## 7b. Corrected transaction classification

Rev 4 lumped seven transactions together as "proof prep". That was wrong: three
of them run *after* the transfer. Cleanup cost must not be charged against
pre-settlement preparation.

| category | txs | bytes | CU | fees | created | closed | rent funded | rent recovered |
|---|---|---|---|---|---|---|---|---|
| **1 pre-transfer proof/context** | 4 | 3,104 | 223,250 | 35,000 | 3 | 0 | 8,539,920 | 0 |
| **2 final confidential transfer** | 1 | **538** | **14,708** | 5,000 | 0 | 0 | 0 | 0 |
| **3 post-transfer cleanup** | 3 | 711 | 9,900 | 15,000 | 0 | 3 | 0 | 8,539,920 |

**Rent is fully recovered**: 8,539,920 lamports funded across three context
accounts, 8,539,920 reclaimed on close. No unavoidable residue.

The final transfer carries **8 accounts, 3 writable**, and those 8 include all
three proof-context accounts — confirming by decoded account list, not
inference, that this instruction consumes them.

## 8. Atomicity headroom — measured

Reported separately, as required. **Proof preparation cost must not be charged
against the final transaction's budget.**

- **Proof preparation:** 7 transactions, 3,815 bytes, 233,150 CU total.
- **Final confidential transfer:** **538 bytes, 14,708 CU, 8 accounts (3 writable)**.
- **Headroom in that transaction:** **694 bytes** below the 1,232-byte legacy
  limit; **185,292 CU** below the 200k default, up to **~1,385,292 CU** with a
  raised compute budget.

For Veil this is a favourable shape. The bond leg is a Token-2022
`transfer_checked` plus the eligibility hook (M2 measured settlement at well
under 100k CU), and 694 bytes is enough for the additional accounts — with
address lookup tables available if not.

**Not yet established** (Phase B work, deliberately not started): whether the
final transfer instruction can be constructed independently of the CLI's plan and
issued as a CPI from `veil-settlement`; and whether proof contexts survive
untouched between preparation and a later settlement transaction. The evidence is
encouraging — contexts are closed by explicit separate transactions *after* the
transfer, not automatically before it — but this has not been tested.
