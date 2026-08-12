# Live demo script

**For a demo you drive in front of people, with questions.** For the recorded
90–120 second version, use [`DEMO_VIDEO_SCRIPT.md`](./DEMO_VIDEO_SCRIPT.md) —
this document is the longer, interruptible one.

Two rules govern the whole thing:

1. **Say which of the two things you are showing, every time you switch.** There
   is a *simulated product walkthrough* and there is *real protocol evidence on
   an isolated validator*. They are separate, and conflating them is the one
   mistake that would cost you the room.
2. **Never quote a number you have not just run.** All of them are on screen in
   the terminal part. Read them off it.

---

## Before you start

Fifteen minutes beforehand, not while people are watching:

```bash
cd apps/web && npm ci && npm run dev
```

```bash
bash scripts/verify.sh --full
```

The second takes several minutes and needs the internet once, to read the real
Token-2022 program from devnet when the isolated validator starts. **Leave its
output on screen.** It is the evidence half of the demo, and scrolling back to
it live looks like you are hunting for something.

If it fails with `clone_upgradeable_programs failed`, that is the public devnet
RPC rate-limiting you. It is environmental, it retries three times on its own,
and it has nothing to do with the protocol. Say so plainly if it happens live —
that is a better look than a silence.

Have open: the browser at `localhost:3000`, a terminal with the passing run, and
`artifacts/m4-integrated-settlement.json`.

---

## Part 1 · The problem (60 seconds, no screen)

Do this before touching anything. It is the part that makes the rest matter.

> You own a bond. I want to buy it. We have agreed a price privately.
>
> One of us has to move first, and whoever moves first can be robbed. Traditional
> markets solve this by putting an institution in the middle that holds both
> sides and swaps them at once. That works, and it means trusting, paying and
> waiting for that institution.
>
> There is a second problem it does not solve: in a bilateral trade, the price
> is commercially sensitive. On a public blockchain everything is visible
> forever.
>
> So you need three things at once — atomic exchange, control over who may hold
> the asset, and a private price. Individually they are all solved. Together they
> fight each other.

If someone says "isn't this just an atomic swap?" — good, that is the right
question, and the answer is Part 3.

---

## Part 2 · The product (2 minutes, browser)

**Say this as you switch to the browser, every time:**

> This is a simulated product walkthrough. It connects no wallet and sends no
> Solana transaction. It exists to show that the journey is comprehensible.

**Overview.** Point at the label. The application says "Demo workspace" itself —
you are not disclaiming something it hides.

**Run guided demo.** Nine steps. Walk through them, narrating:

| Step | What to say |
|---|---|
| 1 · Seller creates | "The bond leaves their account immediately into an account belonging to this one trade. The price is written down only as a sealed value." |
| 2 · Buyer checked | "Eligibility, before anything can move." |
| 3 · Buyer confirms | "They accept the terms." |
| 4 · Funds reserved privately | **Stop here — see below.** |
| 5 · Someone tries to underpay | **The moment of the demo — see below.** |
| 6 · Correct exchange succeeds | "One indivisible step. Both, or neither." |
| 7 · Both sides receive what they agreed | "The seller unseals exactly the agreed price with their own key. The buyer cannot read the seller's balance." |
| 8 · Unused funds returned | "The difference between the envelope and the price." |
| 9 · Accounts close | "Deposits refunded. Nothing is left behind." |

### At step 4, explain the envelope

This is the most misunderstood idea in the product. Get ahead of it:

> The buyer deliberately reserves **more** than the price — and the size of that
> reserve is public. If it were exactly the price, the public reserve would
> publish the private price and the confidentiality would be theatre. So it is a
> deliberately uninformative envelope, and the difference comes back at step 8.
>
> The reserve is not a second price.

### At step 5, slow down

> This is the part I would look at if I were you.
>
> The standard confidential-transfer proofs establish that a payment is *well
> formed*: the payer has the funds, the sealed values are consistent, nothing is
> negative. **None of them says the buyer paid the agreed price.**
>
> So without an extra check, a buyer can settle while underpaying, and the seller
> only finds out when they unseal what they actually received. That is a
> delivery-versus-payment failure, not a privacy one.

Then move to the terminal.

---

## Part 3 · The evidence (3 minutes, terminal)

**Say this as you switch:**

> That was the simulated interface. This is separate: the real programs, deployed
> to an isolated Solana validator, driven end to end.

### Show the three attacks

In the run output, find the three `NEGATIVE:INV22:` lines.

> Three underpayment attacks, against the real deployed program, on the **same
> live agreement that then settles correctly** a moment later. That ordering
> matters — a refusal is only evidence if the thing refusing can demonstrably
> accept.
>
> Each one is rejected by name, and balances and sealed values are byte-identical
> afterwards.

Then the line that lands:

> The first one is the interesting one. **Nothing is cryptographically wrong with
> it.** Every individual proof verifies. The zero-knowledge program accepts all
> four of them. It is the agreement's own sealed price — locked since creation —
> that refuses it.

The second attack is worth thirty seconds if you have them:

> The second uses the *honest* proof, genuinely about the agreed price, paired
> with a cheaper payment. A proof can be true and irrelevant. Catching that is
> why the program reconstructs the payment from the transfer actually being
> submitted, rather than taking the buyer's word for which payment the proof is
> about.

### Show the claims and the numbers

> Twenty of twenty recorded claims hold. The settlement is 977 bytes against a
> 1,232-byte limit.

If asked about compute, read it off the screen and add:

> That is a range, not a point — runs of identical code vary, because six
> derived addresses are searched per settlement and each miss costs about 1,500
> compute units. The worst case observed is about 2,200 under the default limit,
> which is why the explicit compute-limit instruction is load-bearing.

One detail worth volunteering, because it shows the design was measured:

> The range proof needs its own transaction. And the proof accounts are owned by
> the buyer rather than by the escrow — not a preference. With the escrow as
> owner the transaction serialises to 1,237 bytes. Five over the limit.

---

## Part 4 · The honest close (45 seconds)

**Do not skip this and do not soften it.** It is the part that makes everything
before it credible.

> Veil is experimental and unaudited. Nothing has ever been deployed to a public
> cluster — every validator is local and isolated. Every asset is a mock.
>
> The web application is a simulated walkthrough. It sends no transaction.
> Connecting it to the protocol needs browser-side proof generation, and that is
> unbuilt.
>
> That is the specific thing I want help with.

If you are at an event, land on the ask:

> I want people who know Solana to challenge the security model, and to help me
> close the browser proof boundary.

---

## Questions you will get

| Question | Answer |
|---|---|
| "Isn't this just an atomic swap?" | The atomic swap is the easy part and Solana gives it away. The hard part is that a confidential payment can be valid without being *correct* — that is INV-22, and it is what the third attack in the terminal is about. |
| "Why Solana?" | Three things have to coexist: transaction atomicity across programs, a policy that lives on the asset rather than in the app, and native confidential transfers verified by a runtime builtin. And it fits in one 1,232-byte packet at a compute cost I measured. |
| "How private is it really?" | The cash amount is hidden. Almost nothing else is — both parties, the bond, and **the quantity** are all public. For a liquid instrument, quantity plus a known market price bounds the hidden amount, so it is **weak in practice however strong the cryptography**. Say this before they do. |
| "Who can decrypt it?" | The seller reads what they received; the buyer reads their own balance. Token-2022 supports a supervisor key and **this build sets it to `None`** — enabling it means that party can decrypt every amount on that token forever. It is a capability, not a monitoring convenience. |
| "Is it audited?" | No. No professional review of any kind. The automated secret scan is a control against accidents, not an audit. |
| "Is it on devnet?" | No. Nothing has ever been sent to any public cluster. The isolated validator *reads* the real Token-2022 program at genesis; it sends nothing. |
| "What breaks if the buyer disappears?" | After reserving funds, their money is stranded and the seller's record stays open. Only the buyer can produce the proofs to retrieve it. There is no permissionless crank and there cannot be one — that would mean someone else can prove things about your sealed balance. It is recorded as a limitation, not solved. |
| "Can the admin steal anything?" | No, and it is tested nine ways. They cannot choose the beneficiary, cannot choose the destination, cannot withdraw, and cannot touch a sealed balance at all — they get `NothingToQuarantine`. |
| "How big is the team?" | One person. Gaps get filled later through employees, contractors, advisers, auditors and institutional partners. |
| "What would you do next?" | Browser proof generation, then a public devnet deployment with an externally reproducible demonstration. Those two are what separate this from complete. |

### If you do not know

Say so, and say what would settle it:

> I do not know. The way I would find out is to run it — that is how every claim
> in this repository got made.

That answer is stronger than a guess, and it is consistent with everything else
you have just shown.

---

## The rules, one more time

Before you present, read §12 of
[`FOUNDER_WALKTHROUGH.md`](./FOUNDER_WALKTHROUGH.md). The short version:

- Never say production ready, institution ready, audited, compliant, live,
  deployed, anonymous, or 100% complete.
- Never say "private" unqualified — say "the price is confidential", then
  volunteer where it is weak.
- Never quote a number you have not just run, and never quote the low end of a
  compute range.
- Never present the simulated walkthrough as chain activity.
- Never demo on mainnet, and never with real assets.
