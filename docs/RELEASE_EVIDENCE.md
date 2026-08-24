# Hacker House release evidence

This file records the exact gates run for the public Hacker House release. It is
completed from fresh command output immediately before publication.

## Product walkthrough

The main dashboard is simulated and proves only that the settlement journey
renders and can be understood. The separate `/devnet` workspace connects an
installed wallet to the minimal public-devnet baseline program using test
tokens. It is not evidence that the confidential Token-2022 programs are
deployed publicly.

| Gate | Result |
|---|---|
| Node version | `v26.4.0` locally; CI pins Node 22 |
| `npm ci` | Pass — 458 packages installed from the lockfile |
| `npm run verify` | Pass — format, lint, types, tests and build |
| Frontend tests | 76 passing across 10 suites |
| Production build | Pass — Next.js 16.3.0 optimized build |

## Protocol proof

The protocol proof uses real Veil programs on an isolated Solana validator. The
full run may read the Token-2022 program from devnet at validator genesis, but it
sends no public-cluster transaction.

| Gate | Result |
|---|---|
| `bash scripts/verify.sh` | Pass — 17 checks |
| `bash scripts/verify.sh --full` | Pass — 21 checks |
| Integrated settlement claims | 20 of 20 hold in the fresh artifact |
| INV-22 attacks rejected | All three named attacks rejected without moving assets |
| Correct exchange, residual return and closure | Pass — exact private payment, residual recovered, vaults and quote closed |

## Publication safety

| Gate | Result |
|---|---|
| Secret scan | Pass — no secret-shaped tracked file or content found |
| Tracked-file audit | Pass — no keys, ledgers, dependencies or generated binaries tracked |
| Tracked payload | 3.13 MiB (3,280,880 bytes at commit `f49243c`), measured as `git ls-files -z \| xargs -0 cat \| wc -c` — not the local 11 GB workspace |
| Tracked files | 219 |
| Remote | Not created; requires Shaurya's confirmation of the final commit |

Only Git-tracked source and evidence may be published. Local validator ledgers,
build output, dependency folders, keys and the local working folder are not part
of the repository payload.
