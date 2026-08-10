# M4 Phase A — Confidential Transfer Capability Probe

**Date:** 2026-08-10 · **Verdict: CONDITIONAL GO on capability, Phase A INCOMPLETE.**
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
| spl-token CLI | **5.6.1** — has the full confidential command set | `spl-token --version` |
| Build toolchain | Solana 3.1.10 / platform-tools 1.52 / rustc 1.89.0 | unchanged from M0 |
| Local validator CLI | Agave 4.1.2 | installed |
| Anchor | 1.1.2 | unchanged |
| LiteSVM | 0.10.0 + `precompiles` feature | `tests/Cargo.toml` |
| ZK builtin locally | registered and invocable | `tests/confidential/zk_probe.rs` |

## 5. What is NOT yet proven — the reason Phase A is incomplete

The full lifecycle demanded by Phase A step 4 has **not** been executed:

- create a confidential-transfer-enabled mock VUSD mint
- configure sender/recipient confidential accounts
- deposit, apply pending balance, confidential transfer, apply, decrypt, reconcile
- close proof/context accounts and recover rent
- record signatures, compute, sizes, rent

**Blocker:** the devnet faucet is IP rate-limited. Ten airdrop attempts across
several minutes, at 1 and 2 SOL, all returned:

```
Error: airdrop request failed. This can happen when the rate limit is reached.
```

The deploy wallet `8iGUm4mw1fgxCPvMaojum4TVivk3u43YNEFv4pQw3Zui` holds 0 SOL.
Every remaining step needs an on-chain fee payer.

Workarounds deliberately **not** taken: the web faucet requires solving a
challenge in a browser; forking mainnet gains nothing because mainnet carries the
same historical feature accounts; and substituting a mocked proof program is
explicitly forbidden and would invalidate the whole exercise.

## 6. Compute / size / rent measurements

**None recorded.** They require the lifecycle in §5. No numbers are given rather
than estimated ones — an estimate here would be indistinguishable from a
measurement in the final report, which is exactly the failure mode this gate
exists to prevent.

## 7. Verdict

**CONDITIONAL GO on capability. Phase A INCOMPLETE. Not proceeding to Phase B or C.**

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
