# Release checklist — publishing this repository

**Nothing in this document has been executed.** No GitHub repository exists, no
remote is configured, and nothing has been pushed. Every step below needs
Shaurya's explicit approval before it is run.

Last audited: 2026-08-12, at commit `e97aa72`.

---

## 1. What would be published

| Area | Files |
|---|---|
| `apps/web` — the simulated walkthrough | 79 |
| `programs` — the two on-chain Rust programs | 43 |
| `tests` — the Rust suite | 26 |
| `tools` — out-of-workspace crates | 16 |
| `docs` | 16 |
| `scripts` | 11 |
| `artifacts` — measured evidence | 9 |
| root (README, LICENSE, manifests, lockfiles) | 9 |
| `docs/screenshots` — PNG evidence | 8 |
| `.github` — CI | 1 |
| **Total tracked** | **218** |

**Payload: 3.6 MB of tracked source, 4.1 MB of Git objects.** Not the 11 GB
working folder — that is build output, dependency trees and validator ledgers,
all ignored.

To see the exact list before approving:

```bash
git ls-files
```

## 2. What would NOT be published, and why

| Excluded | Reason |
|---|---|
| `.keys/`, `**/id.json`, `*.pem`, `*-wallet.json`, `elgamal-*.json` | Key material. A committed key is in the history forever. |
| `.env`, `.env.*` | Values, not names. |
| `target/`, `tools/**/target/`, `.anchor` | Build output — 10+ GB, all regenerable. |
| `node_modules`, `.next`, `out`, `dist` | Dependencies and build caches. |
| `.localnet/`, `test-ledger`, `*.log` | Ephemeral validator ledgers. |
| `.claude/` | Machine-specific agent state. |

Verified two ways: `scripts/secret-scan.sh` checks what is *tracked* (not the
working tree), and the entire Git history — all 883 objects across every commit
— was scanned for secret-shaped paths and for keypair-shaped content. Both
clean.

## 3. Suggested repository description

> Experimental Solana DvP protocol: atomically delivers an eligibility-gated
> Token-2022 asset against an exact confidential payment, rejecting valid-looking
> underpayments. Unaudited prototype, isolated validator only.

Under 350 characters, states what it is, and puts the disclaimer in the
description rather than only in the README — because the description is what
appears in search results and link previews, which is where a misleading claim
would do the most damage.

## 4. Suggested topics

`solana` · `token-2022` · `confidential-transfers` · `zero-knowledge` ·
`delivery-versus-payment` · `settlement` · `anchor` · `defi` · `rust` ·
`tokenization`

Deliberately **not** included: `production`, `enterprise`, `institutional`,
`compliant`, `secure`. Every one of those would be a claim this project cannot
support.

## 5. Pre-publication gates — all executed 2026-08-12

| Gate | Result |
|---|---|
| `bash scripts/verify.sh` | **PASS — 17 checks** |
| `bash scripts/verify.sh --full` | **PASS — 21 checks**, fresh 20/20 settlement |
| `cd apps/web && npm run verify` | **PASS — 75 tests, 9 suites** |
| `bash scripts/secret-scan.sh` | **PASS — 217 tracked files, clean** |
| Full Git history secret scan | **PASS — 883 objects, clean** |
| `git diff --check` | **clean** |
| Clean clone → `npm ci` → frontend gate | **PASS** |
| Clean clone → `scripts/verify.sh` | **PASS — 17 checks** |
| Internal links across all markdown | **all resolve** |
| Accessibility basics, 7 release routes | **PASS** |
| `npm audit` | **0 vulnerabilities** |

## 6. Decisions Shaurya must make before anything is created

1. **Repository name.** `veil-dvp` is the working name. `Cargo.toml` carries
   **no** `repository` field — a placeholder URL pointing at a repository that
   does not exist was removed, because it looks real in a manifest a reader
   trusts. §8 sets it once the name is decided.
2. **Visibility.** Public or private.
3. **The exact commit to publish.**
4. Whether to publish a tagged release, or just the branch.

## 7. The order to do it in

Nothing here runs without approval on all four decisions above.

```bash
# 1. Confirm what is going out
git ls-files | wc -l && git log --oneline -1
```

```bash
# 2. Create the repository — only after explicit approval of name and visibility
gh repo create <name> --<public|private> --source=. --remote=origin --description "..."
```

```bash
# 3. Push
git push -u origin main
```

```bash
# 4. Topics
gh repo edit --add-topic solana,token-2022,confidential-transfers,zero-knowledge,delivery-versus-payment,settlement,anchor,rust
```

## 8. Immediately after publishing

- [ ] Confirm the README's warning block renders as the first thing a visitor
      sees, above the fold.
- [ ] Confirm the screenshots load.
- [ ] Confirm no GitHub Pages site was created by accident.
- [ ] Re-run `bash scripts/secret-scan.sh` against the *published* clone.
- [ ] Add `repository = "https://github.com/<owner>/<name>"` to `Cargo.toml`
      `[workspace.package]`, and commit.

## 9. What must never accompany a release

- No claim of being audited, production ready, institution ready, compliant or
  live.
- No deployment to any public cluster as part of publishing.
- No token, sale, or fundraising instrument.
- No description implying the web application talks to a chain. It does not.

See [`FOUNDER_WALKTHROUGH.md`](./FOUNDER_WALKTHROUGH.md) §12 for the full list.

---

## 10. Current state

| | |
|---|---|
| Branch | `main` |
| Git remotes | **none configured** |
| Public-cluster deployment | **none, ever** |
| Published | **no** |
