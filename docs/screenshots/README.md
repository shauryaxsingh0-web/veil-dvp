# Screenshots — what they are and how they were captured

Every image in this directory is a **real capture of the running application**,
not a mockup, not a design file, and not retouched. They are all captures of the
**simulated product walkthrough**. Those labels are part of the evidence rather
than something to crop out.

---

## What captured them

Headless Chrome against the development server. No plugin, no screenshot
service, nothing that could alter the page:

```bash
cd apps/web && npm ci && npm run dev
```

```bash
bash scripts/capture-screenshots.sh
```

That script is committed, so anyone can reproduce these images from a clean
clone and compare them. It fails loudly if the dev server is not running, and it
refuses to write a file for a page that returned a not-found body — an earlier
capture silently produced a "Settlement not found" page because the URL used a
settlement's *reference* rather than its *id*, and a screenshot of an error page
filed as evidence of a feature is exactly the kind of thing this project exists
not to do.

Viewport is 1440 px wide. Heights are per-page so each capture shows the whole
page rather than a fold.

---

## The images

| File | Route | What it is evidence of |
|---|---|---|
| `01-overview.png` | `/` | The explicitly labelled Demo workspace, settlement actions and recent simulated activity. |
| `02-settlements.png` | `/settlements` | Settlement-only history across four tabs, with search, sort and a privacy filter. |
| `03-settlement-detail.png` | `/settlements/s-2190` | The core screen: private agreed payment masked by default, public cash reserve separate, and a seven-stage timeline. |
| `04-protocol-proof.png` | `/how-it-works` | The visible boundary between the simulated frontend and measurements from real programs on an isolated validator. |
| `05-guided-demo.png` | `/demo` | The nine-step settlement walkthrough, starting with creation and including the simulated underpayment refusal. |
| `06-create-flow.png` | `/settlements/new` | The four-step simulated create flow and the explanation that reserve and payment are not two prices. |
| `07-receipt.png` | `/settlements/s-2190/receipt` | Receipt and the sanitized evidence download. |

---

## What these screenshots do **not** show

Stated so nobody has to infer it:

- **No wallet is connected in any of them.** Wallet connection is deliberately
  outside this release because the simulated adapter cannot submit a Veil
  settlement.
- **No real settlement is shown.** Every settlement in these images is
  deterministic demo data. The application never fabricates a transaction
  signature — where a real adapter would return one, it returns nothing and the
  screen says the step was simulated. That is visible in
  `03-settlement-detail.png`.
- **No confidential amount is revealed in any capture.** The reveal is an
  explicit local action by the key holder and was deliberately not performed
  before capturing, so no plaintext price is committed to this repository.
- **Nothing here is evidence about the protocol.** Protocol evidence is
  `artifacts/m4-integrated-settlement.json` and the runs in `scripts/`. A
  screenshot proves a screen renders; it proves nothing about a chain.
