# Deploying the walkthrough to Vercel

**What gets deployed is the simulated product walkthrough and nothing else.** It
connects no wallet, sends no Solana transaction, and reaches no cluster. The
protocol evidence in this repository comes from an isolated local validator and
is not part of a deployment. Read [`LIMITATIONS.md`](./LIMITATIONS.md) before
sharing a URL with anyone.

---

## Why the first attempt failed

This is a **monorepo, and its root is not a JavaScript project**:

```
veil-dvp/
├── Cargo.toml          ← the root is a Rust/Anchor workspace
├── programs/           ← the two on-chain programs
├── tests/
└── apps/web/           ← the Next.js app lives HERE
    └── package.json
```

Vercel imports a repository and, by default, looks for a project at the
repository root. There is **no `package.json` at the root of this repository** —
so Vercel finds no framework, has nothing to install, and fails before it builds
anything.

Nothing was wrong with the application. Verified from a clean checkout, exactly
the commands Vercel runs:

```bash
cd apps/web && npm ci && npm run build
```

That succeeds and emits all 15 routes.

---

## The fix — one setting, which no file can replace

**Set the project's Root Directory to `apps/web`.**

This is a Vercel *project setting*, not something a committed file can do, and it
is worth being blunt about that: adding `vercel.json` alone will **not** fix the
deployment. Vercel reads `vercel.json` *from the Root Directory* — so until the
Root Directory is right, the file is never even read.

### On a new import

1. **Add New → Project**, select `veil-dvp`.
2. Before clicking Deploy, expand **Root Directory** and choose **`apps/web`**.
3. Framework Preset should then auto-detect **Next.js**. Deploy.

### On the existing failed project

1. **Settings → Build and Deployment → Root Directory**.
2. Set it to `apps/web`, save.
3. **Deployments → ⋯ → Redeploy** on the most recent commit.

---

## What `apps/web/vercel.json` does once the Root Directory is set

| Key | Why |
|---|---|
| `framework: nextjs` | Explicit rather than inferred, so a future directory change cannot silently turn this into a static-file deploy. |
| `installCommand: npm ci` | **`npm ci`, never `npm install`.** `ci` installs exactly what `package-lock.json` pins and fails if the lockfile has drifted. `install` would silently resolve newer versions, so the deployed build could differ from the audited one. Reproducibility is the whole point of this repository. |
| `buildCommand: npm run build` | The same script CI runs. |
| `X-Robots-Tag: noindex, nofollow` | The app already sets `robots: { index: false, follow: false }` in `app/layout.tsx`. The header says the same thing at the HTTP level, which is what crawlers that ignore meta tags actually honour. **An unaudited prototype that simulates a securities settlement system should not be in search results.** |

---

## After it deploys — check these

- The **⚠️ warning block** is the first thing on `/`, not below the fold.
- The header shows the **Simulated UI** badge on every page.
- `/settlements/s-2190` shows the payment masked behind **Reveal privately**, and
  the banner saying no transaction signature exists.
- `/market/*` redirects to `/settlements/new`, and `/assets` redirects to `/` —
  discovery is deliberately outside this release.
- `curl -sI <url> | grep -i x-robots-tag` returns `noindex, nofollow`.

---

## What you must not say about the deployed URL

The full list is [`FOUNDER_WALKTHROUGH.md`](./FOUNDER_WALKTHROUGH.md) §12. The
two that matter most for a link someone can click without context:

- **Not "the app is live".** The walkthrough is live. The protocol is not
  deployed anywhere, and the page sends no transaction.
- **Not a demo of Solana activity.** Nothing on that URL touches a chain. Every
  settlement shown is deterministic simulated data, and the application says so
  on every screen — do not narrate it as if it were otherwise.
