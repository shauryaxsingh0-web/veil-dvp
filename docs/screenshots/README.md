# Screenshots — what they are and how they were captured

Every image in this directory is a **real capture of the running application**,
not a mockup, not a design file, and not retouched. They are all taken in **demo
mode**, which is the only mode that works end to end today, and the demo labels
visible in them are part of the evidence rather than something to crop out.

---

## What captured them

Headless Chrome against the development server. No plugin, no screenshot
service, nothing that could alter the page:

```bash
cd apps/web && npm install && npm run dev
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
| `01-dashboard.png` | `/` | Work-first home: what needs you, the four counts, market preview, recent activity. Note the `Demo` chip in the header — the network indicator is never absent. |
| `02-market.png` | `/market` | Discovery as a noticeboard: two sides, nine filters, eligibility per row. Every record carries a demo label because none of this is on chain. |
| `03-settlements.png` | `/settlements` | Full history across four tabs, with search, sort and a privacy filter. |
| `04-settlement-detail.png` | `/settlements/s-2190` | The core screen. Protected payment shown as `••••••` with an explicit **Reveal privately** action; reserved amount public; the seven-stage timeline tagged `On Solana` / `Visible to everyone` / `Amount protected`; and the banner stating plainly that **no transaction signatures exist for demo data**. |
| `05-how-it-works.png` | `/how-it-works` | The six protections, each carrying the real measured evidence from `artifacts/`. |
| `06-demo.png` | `/demo` | The twelve-step guided demo, including the underpayment refusal. |
| `07-create-flow.png` | `/settlements/new` | The guided four-step create flow. |
| `08-assets.png` | `/assets` | Holdings split available / reserved / pending, plus protected cash that must be deliberately revealed. |
| `09-receipt.png` | `/settlements/s-2190/receipt` | Receipt and the sanitized evidence download. |
| `10-market-listing.png` | `/market/sell/l-102` | A listing detail with **Request terms** — Veil is not an order book, so this opens a negotiation rather than executing a trade. |

---

## What these screenshots do **not** show

Stated so nobody has to infer it:

- **No wallet is connected in any of them.** The wallet boundary is real, but
  these captures were taken without a wallet extension installed, which is why
  the header shows the demo indicator rather than an address.
- **No real settlement is shown.** Every settlement in these images is
  deterministic demo data. The application never fabricates a transaction
  signature — where a real adapter would return one, it returns nothing and the
  screen says the step was simulated. That is visible in
  `04-settlement-detail.png`.
- **No confidential amount is revealed in any capture.** The reveal is an
  explicit local action by the key holder and was deliberately not performed
  before capturing, so no plaintext price is committed to this repository.
- **Nothing here is evidence about the protocol.** Protocol evidence is
  `artifacts/m4-integrated-settlement.json` and the runs in `scripts/`. A
  screenshot proves a screen renders; it proves nothing about a chain.
