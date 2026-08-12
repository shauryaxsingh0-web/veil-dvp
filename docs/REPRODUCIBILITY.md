# Veil DvP — Reproducibility, Verification and Repository Hygiene

**2026-08-12, release-candidate revision.** How to verify this project from a
clean clone, what is deliberately not in Git, and where the disk usage actually
is.

---

## 1. One command

```bash
bash scripts/verify.sh
```

Runs the whole fast gate — preflight, secret scan, format, build, lint, the full
Rust suite (**188 tests**), the out-of-workspace balance verifier (**17 tests**),
and artifact/arch assertions. Needs no network, no validator and no wallet.
**17 checks.**

```bash
bash scripts/verify.sh --full
```

**21 checks.** Everything above, plus an isolated local validator: deploys both
programs, drives a complete confidential settlement through them, executes the
three INV-22 attacks, terminates the lifecycle, and asserts all **20** claims in
`artifacts/m4-integrated-settlement.json` hold.

It also asserts the artifact was **written by that run**. That check exists
because it was needed: an earlier revision printed "all 20 claims hold" from the
*committed* file while the settlement itself had failed to start, which is
precisely the kind of false green this gate is supposed to make impossible. If
the run does not complete, the committed artifact is now not consulted at all.

The frontend has its own single gate — prettier, eslint, `tsc --noEmit`, **72
tests across 9 suites**, and a production `next build`:

```bash
cd apps/web && npm run verify
```

The split matters. Anything involving a zero-knowledge proof **cannot** run in
the fast gate, because LiteSVM has no ZK ElGamal Proof program. Pretending
otherwise would be the mock-masquerading-as-a-feature this project refuses.

### Preflight fails with the fix, not with "command not found"

Each missing prerequisite prints the exact command that resolves it — including
the two-Solana situation, where `anchor build` wants 3.1.10 and the validator
wants 4.1.2:

```
agave-install init 4.1.2    # before --full
agave-install init 3.1.10   # before anchor build
```

---

## 2. What a fresh clone needs, and what it does not

A clone requires: Rust (pinned to 1.89.0 by `rust-toolchain.toml`), Anchor
1.1.2, the Solana CLI, and Python 3 (used only to read ELF headers and JSON).

It requires **nothing** that is ignored or present only on the original machine.
Verified by construction: the fast gate builds the programs from source, and the
LiteSVM suite loads the `.so` files that build produces. There is no checked-in
binary, no fixture that came from a local wallet, and no path outside the repo.

`.keys/` is ignored and is **not** needed to verify — every script that needs a
signer generates an ephemeral one into a gitignored directory.

---

## 3. What is intentionally excluded from Git

| Excluded | Why |
|---|---|
| `.keys/`, `**/id.json`, `*.pem`, `*-wallet.json`, `elgamal-*.json` | Key material. A committed key is in the history forever. |
| `.env`, `.env.*` (except `.env.example`) | Values, not names. |
| `target/`, `tools/**/target/`, `.anchor` | Build output; regenerable. |
| `node_modules`, `.next`, `out`, `dist`, `*.tsbuildinfo`, `.vercel` | Frontend dependencies and build caches. |
| `.localnet/`, `test-ledger`, `*.log` | Ephemeral validator ledgers and logs. |
| `.claude/settings.local.json` | Machine-specific agent state, not project config. |
| `.DS_Store`, `.idea`, `.vscode/*` | OS and editor noise. |

`scripts/secret-scan.sh` enforces this rather than trusting `.gitignore`, and CI
runs the identical script so the two cannot drift. It reports the tracked-file
count on every run, so the number is never quoted from a document that has gone
stale — which this line previously was.

### What the scan checks

1. Secret-shaped tracked paths (`.keys/`, `id.json`, `*.pem`, `.env`, …).
2. Raw ed25519 keypairs — a 64-element JSON byte array pasted anywhere.
3. RPC URLs carrying what looks like an API key.
4. Hardcoded credential assignments with a real-looking value.
5. **Project-specific:** secret key material or a *decrypted* balance persisted
   into `artifacts/`. The artifacts record ciphertexts, sizes and compute units;
   a decrypted amount keyed to a party would contradict the entire product
   claim.

Automated scanning is a control against accidents. **It is not an audit and does
not replace one.**

---

## 4. Storage: 11 GB locally, of which 3.13 MiB is the repository

The gap between those two numbers is the entire point of this section, so both
are stated with the command that produced them.

**What would actually be published — 3.13 MiB across 219 tracked files**, or
3,280,880 bytes exactly as measured at commit `f49243c`. That exact total moves
by a few hundred bytes whenever a document like this one is edited, so the
command is the authority and the number is a claim about one named commit:

```bash
git ls-files -z | xargs -0 cat | wc -c && git ls-files | wc -l
```

**Everything else on disk is regenerable build output.** Measured on the
development machine 2026-08-12 with `du -sh`; these will drift with every build
and are indicative of proportion, not exact:

| Path | Size | Regenerable? |
|---|---|---|
| `target/` | 8.6 GB | Yes — `anchor build` |
| `tools/m4-context-probe/target/` | 1.1 GB | Yes — `cargo build` in that crate |
| `tools/m4-balance-verifier/target/` | 615 MB | Yes |
| `apps/web/node_modules/` | 490 MB | Yes — `npm ci` |
| `.localnet/` | 271 MB | Yes — every script resets its own ledger |
| `apps/web/.next/` | 206 MB | Yes — `next build` |
| `tools/m4-cpi-spike/target/` | 17 MB | Yes |

> **`du` versus the byte sum.** The table above uses `du`, which rounds every
> file up to a disk block — fine at gigabyte scale, misleading at megabyte
> scale. An earlier revision of this repository quoted the tracked payload as
> "3.6 MB" from `du` and "3.07 MiB" elsewhere; both described the same files.
> The byte-sum command above is the one to quote.

### Safe cleanup — reported, not executed

These are safe in the sense that everything removed is rebuilt by
`scripts/verify.sh`. They are **not run automatically**, because a 10 GB
deletion is the user's decision and a rebuild costs real minutes.

```bash
cargo clean                                                   # ~8.6 GB
```

```bash
cargo clean --manifest-path tools/m4-context-probe/Cargo.toml
cargo clean --manifest-path tools/m4-balance-verifier/Cargo.toml
cargo clean --manifest-path tools/m4-cpi-spike/Cargo.toml     # ~1.8 GB
```

```bash
rm -rf .localnet                                              # ~271 MB
```

```bash
rm -rf apps/web/.next                                         # ~206 MB
```

`docs/screenshots/` (1.1 MB) is tracked on purpose. It is the only binary
content in the repository, it is regenerable with
`bash scripts/capture-screenshots.sh`, and it is committed because a public
reader should be able to see the product without installing anything.

One caveat worth stating before running the first one: `cargo clean` removes
`target/deploy/*.so`, and the LiteSVM suite loads those. The next
`cargo test --workspace` will fail with a clear message until `anchor build` has
run again — which `scripts/verify.sh` does in the right order anyway.

Do **not** delete `.keys/` — it is gitignored, so a deletion is unrecoverable,
and it holds the project-local devnet deploy wallet.

---

## 5. Why the versions are pinned where they are

| Pin | Value | Reason |
|---|---|---|
| `rust-toolchain.toml` | rustc **1.89.0** | What Anchor 1.1.2's platform-tools validate against; the host stable (1.97.1) produces artifacts `anchor build` rejects. |
| `anchor-lang` / `anchor-spl` | `=1.1.2` | The CLI that generates the IDL and the crate that defines the accounts must be the same version or the IDL silently drifts from the deployed bytecode. |
| `spl-token-2022-interface` | `2.1.0` | The family `anchor-spl 1.1.2` builds on. Using a different one would put two copies of the token types in the graph. |
| `solana-zk-sdk` (programs) | `4.0.0` | What `spl-token-confidential-transfer-proof-extraction 0.5` requires. Correct for the programs, which only *read* proof contexts. |
| `solana-zk-sdk` (harness, renamed `zk`) | `7.0.1` | **Proof generation only.** The Fiat–Shamir transcript changed between 4.0.0 and 7.0.1, so a 4.0.0 proof is rejected outright by the live ZK program. Measured, not inferred. |
| `litesvm` | `0.10.0`, `precompiles` feature | Bundles Token-2022 v10, so the token CPIs under test are real. Without `precompiles` the Ed25519 program is never registered and M3 fails with `InvalidProgramForExecution`. |
| Solana CLI | **3.1.10** for `anchor build`, **4.1.2** for the validator | Anchor 1.1.2 pins 3.1.10; Agave 4.1.2 refuses sbpf v0 and is where the ZK program is invocable. Both are installed; `agave-install init` switches. |
| `Cargo.lock` | committed | The `solana-*` crates are a co-versioned family and LiteSVM depends on them by range; exact pins deadlock resolution. The lockfile is the right tool for reproducibility, not `=` everywhere. |

The full reasoning for each is in `docs/MASTER_SPEC.md` §10 and the version-trap
table in `CLAUDE.md`.

---

## 6. Dependency inventory

`Cargo.lock` is the authoritative bill of materials for the Rust side and is
committed. To produce a human-readable inventory:

```bash
cargo tree --workspace --edges normal
```

To check for known advisories (installs a tool; not run automatically):

```bash
cargo install cargo-audit && cargo audit
```

```bash
cargo install cargo-deny && cargo deny check licenses advisories
```

Neither has been run as part of this milestone, so **no claim is made here about
the advisory status of the dependency tree.** Running them is on the
mainnet-readiness checklist, not on the local gate, because both require network
access and a tool install that a clean-clone verification should not assume.

---

## 7. What this does not establish

- **Not an audit.** No independent professional review has taken place.
- **Not production safety.** See `docs/LIMITATIONS.md`.
- **Not a mainnet claim.** No public cluster has ever been deployed to. The only
  network access anywhere in the project is `--full` **reading** the real
  Token-2022 program from devnet at genesis; no transaction is ever sent to a
  public cluster.
- **Not a dependency-safety claim.** `cargo audit` and `cargo deny` have not been
  run as part of this milestone.
