# Founder walkthrough

**The document to learn this project from.** Every section states what happens
in plain English first, then names the exact program, instruction and file that
implements it, then names the test that proves it.

Written for the person who has to stand up and answer questions about Veil
without a slide deck. If someone asks "how do you *know* that?", the answer is
in the third column of every table here, and it is always a command you can run
in front of them.

Read [`ARCHITECTURE_LAYMAN.md`](./ARCHITECTURE_LAYMAN.md) first if you want the
no-jargon version. §12 of this document — **what you must never claim** — is the
most important section and should be read even if you skip everything else.

---

## 1. Before a trade exists

Nothing in Veil starts a relationship. Two institutions already know each other,
have already been approved, and have already agreed a price by whatever means
OTC desks use today.

Three things must be true before a settlement can be created:

| What | Who does it | Where |
|---|---|---|
| The mock bond and mock cash tokens exist | Issuer | Token-2022 mints, created per run |
| Both parties are approved to hold the bond | Eligibility administrator | `eligibility-hook`, `approve_participant` |
| The price is agreed, and the buyer has disclosed it to the seller | The two parties, off chain | not on chain at all — see §7 |

That last row is a real protocol requirement and it surprises people, so it is
worth being ready for. The sealed price is sealed **under the buyer's key**, so
the seller *cannot read it*. Before signing, the seller must receive the amount
and its unsealing factor from the buyer and recompute the sealed value
themselves. Once they sign, it is locked forever — it is inside the agreement's
fingerprint from that moment.

**Implemented in:** `tests/src/bin/integrated.rs`, which performs the disclosure
and also asserts that a *different* amount fails to reproduce the sealed value —
so the check is not vacuous.

---

## 2. The seller's flow

**Plain English.** The seller says what they are selling, to whom, how much, and
by when. The bond leaves their account immediately.

| Step | Instruction | File |
|---|---|---|
| Create the agreement, seal the price, escrow the bond | `create_quote_confidential` | `programs/veil-settlement/src/instructions/create_quote.rs` |
| Cancel before the buyer commits | `cancel_quote` | `instructions/cancel_quote.rs` |
| Take the bond back after expiry | `reclaim_escrow` | `instructions/reclaim_escrow.rs` |
| Tidy the record away | `close_quote` | `instructions/close_quote.rs` |

**The thing to understand.** Creating the agreement computes a **terms
fingerprint** over every economic fact: both parties, both assets, the quantity,
the sealed price, the expiry, a one-time number, the exact program deployment
and the exact cluster. Every settlement path recomputes that fingerprint from
the accounts actually handed in and refuses if it differs.

That is why a trade cannot be edited after the fact, replayed onto a different
network, or pointed at a different deployment.

**Enforced in:** `programs/veil-settlement/src/state/quote.rs::compute_terms_hash`
**Proven by:** `tests/unit/properties.rs` — `distinct_terms_never_collide`,
`a_single_bit_flip_changes_the_hash`,
`transposing_same_width_fields_changes_the_hash`.

---

## 3. The buyer's flow

**Plain English.** The buyer is checked, accepts, puts cash in, and then seals
it.

| Step | Instruction | File |
|---|---|---|
| Accept and fund the cash escrow | `accept_quote` | `instructions/accept_quote.rs` |
| Convert the cash to a sealed balance | `prepare_confidential_escrow` | `instructions/prepare_confidential_escrow.rs` |
| Settle | `settle_confidential` | `instructions/settle_confidential.rs` |
| Recover the unused reserve | `withdraw_confidential_escrow` | `instructions/withdraw_confidential_escrow.rs` |

### The envelope, and why it is not a second price

The buyer reserves **more than the price** — in the recorded run, 120,000 units
of mock cash against a 95,000 price, leaving a 25,000 residual.

If the reserve equalled the price, the public reserve would publish the private
price, and the whole confidentiality claim would be theatre. The reserve is
therefore a deliberately round, uninformative envelope.

**This is the single most misunderstood screen in the product**, so the create
flow says it in prose: *the reserve is not a second price.*

### Why `prepare_confidential_escrow` has to exist

An ordinary token account is not ready to hold a sealed balance. Four Token-2022
operations are needed — make room, configure, deposit, apply — and every one of
them requires the **owner's** signature. The cash escrow's owner is a program
address, not a person. So all four have to be program-signed, which is precisely
what this instruction is.

Discovering that this instruction was missing was the "the confidential path
does not actually work yet" moment of the project.

---

## 4. Where the assets wait

Not with Veil, and not with a delegate.

Each trade gets **two escrow accounts of its own**, derived from that one
agreement:

```
bond escrow  = address derived from ("vault", this agreement, the bond)
cash escrow  = address derived from ("vault", this agreement, the cash)
```

The alternative — asking users to approve Veil as a *delegate* over their live
accounts — was rejected. A delegate is a standing permission over a real wallet
that is easy to leave dangling and hard to reason about when a user has several
open trades. An escrow holds exactly the amount in question, cannot be reused
for anything else, and is closed when the trade ends.

**Say this if challenged on custody:** the program can move the cash but cannot
read it; the buyer can read the cash but cannot move it alone. Both halves have
been proven insufficient on their own against a real validator — the key holder
signing directly fails with `OwnerMismatch`, and the program using someone
else's proofs fails with `ConfidentialTransferElGamalPubkeyMismatch`.

**Proven by:** `artifacts/m4-split-authority.json`, 9 of 9 claims.
**Invariant:** INV-14, no hidden custody.

---

## 5. How the atomic exchange actually works

**Plain English.** Both transfers are issued from one instruction of one
transaction. If either fails, Solana discards every change the transaction made.

This is worth being precise about under questioning, because people hear
"atomic" and assume you built a rollback mechanism:

> There is no rollback. Nothing is compensated and nothing is reversed. The
> failed work is never committed in the first place. Solana buffers account
> changes and only writes them if the entire transaction succeeds.

**Implemented in:** `instructions/settle_confidential.rs::handle_settle_confidential`
— the public bond transfer and the sealed cash transfer are two cross-program
calls from one instruction.

**Proven by:** `tests/adversarial/settlement.rs` —
`a_failure_anywhere_in_the_transaction_discards_the_settlement`,
`a_preceding_failure_also_discards_the_settlement`. Both take a snapshot of
every account before and assert byte-for-byte equality after.

**Invariants:** INV-01 atomicity, INV-13 rollback.

### What the settlement checks before it moves anything

In order, from `handle_settle_confidential`:

1. the agreement is in the right state, and has not expired (INV-06, INV-07);
2. the terms fingerprint recomputed from the supplied accounts matches (INV-03);
3. each proof is owned by the ZK program, is long enough, and has the right type
   (INV-12);
4. the proofs are about *these* accounts — the sealed keys in each proof are
   compared against the keys on the real token accounts (INV-12);
5. **the amount binding** (INV-22, §6);
6. the escrows are the derived addresses, and the destinations are the bound
   accounts (INV-08, INV-09).

---

## 6. What INV-22 prevents, and why underpayment fails

**This is the section to know cold. It is the project's contribution.**

**Plain English.** The three standard proofs establish that a sealed payment is
*well formed*. None of them establishes that it is the *agreed amount*. Without
a fourth check, a buyer can take delivery while underpaying, and only the
seller's later unsealing reveals it.

**What Veil adds.** A fourth proof, plus five checks in
`programs/veil-settlement/src/confidential_binding.rs::verify_amount_binding`:

1. the proof is owned by the ZK program, long enough, and the right type;
2. its first key is the cash escrow's sealed key (the buyer's);
3. its second key is the seller's sealed key;
4. its first sealed value **byte-equals the price sealed into the agreement**;
5. its second sealed value **byte-equals the destination value of the transfer
   actually being submitted** — which Veil reconstructs on chain from the
   transfer's own low and high halves using elliptic-curve arithmetic.

**Step 5 is the one to explain if you only explain one.** Without it, a buyer
can hand over a proof that is completely *true* and completely *irrelevant* —
a proof about a different payment. A binding that can be satisfied by a proof
about some other transfer is decoration.

### The three attacks, and why they are convincing

All three run against the **real deployed program**, on the **same live
agreement** that then settles correctly. That ordering is the point: a refusal
only counts as evidence if the thing refusing is demonstrably capable of
accepting.

| # | What the attacker does | Result |
|---|---|---|
| 1 | Pays 90,000 instead of 95,000, with a complete, valid set of proofs, including a binding proof that genuinely proves what it claims | `AmountBindingCommitmentMismatch` |
| 2 | Uses the **honest** binding proof — truly about the agreed price — paired with the cheaper payment | `AmountBindingTransferMismatch` |
| 3 | Correct price and commitment, but the binding proof is stated under a third party's key | `AmountBindingDestinationKeyMismatch` |

Balances and sealed values are byte-identical afterwards in every case.

**Attack 1 is the one that matters, and here is the line to use:**

> Nothing is cryptographically wrong with the attacker's submission. Every
> individual proof verifies. The ZK program accepts all four of them. It is the
> agreement's own sealed price — locked since creation — that refuses it.

**Attack 2 earns its place separately** because it demonstrates that a proof can
be true and irrelevant, which is exactly what step 5 exists to catch.

**Proven by:** 17 host tests in `tests/confidential/binding.rs` plus 4 module
unit tests, and the three live attacks in
`artifacts/m4-integrated-settlement.json`.

One detail that will come up if you are talking to a cryptographer: the prover
itself **refuses to build on inconsistent inputs** — it checks that the first
value decrypts to the claimed amount under your key, and that the second is the
correct encryption under the supplied unsealing factor. An attacker cannot
simply lie to the prover. That is why attack 1 has to change the commitment it
proves about, and attack 2 has to reuse a context built for another transfer.

---

## 7. What each party can see

| Fact | Public | Seller | Buyer | Auditor |
|---|---|---|---|---|
| Both addresses | yes | yes | yes | yes |
| Which bond, and **how many** | yes | yes | yes | yes |
| Timing, to the second | yes | yes | yes | yes |
| That a sealed payment happened | yes | yes | yes | yes |
| Compliance status of both parties | yes | yes | yes | yes |
| **The price paid** | **no** | yes | yes | would be |
| The buyer's remaining balance | no | **no** | yes | would be |

**On the auditor column.** Token-2022 supports registering a supervisor key on
the money, and the proof path accepts one. **Veil sets it to `None`.** Say this
carefully: enabling it means the auditor can decrypt *every* amount on that
token, forever. It is a capability, not a monitoring convenience, and this build
does not have it.

**Proven by:** `destination_unreadable_by_buyer` in the settlement artifact —
the buyer's key returns `None` against the seller's balance.

### Be first to say where this is weak

Do not let someone else point this out:

- The bond quantity is public and the price is not, **but they are linked**.
  Anyone who knows the market price of that bond at that slot can bound the
  hidden amount. For a liquid instrument this makes confidentiality **weak in
  practice, however strong the cryptography**.
- Repeat trading between the same parties reveals structure.
- If the buyer funds an envelope exactly equal to the price and settles
  immediately, the public deposit reveals the private price.

The mitigation for the last two is behavioural. Veil does not enforce it and
does not claim the privacy that only careful use would provide.

Full inventory: [`PRIVACY_MODEL.md`](./PRIVACY_MODEL.md) §5.

---

## 8. How eligibility works

**Plain English.** The bond carries its own rule. Every transfer of it — by
anyone, through any software — calls a small program that can refuse.

| Piece | Purpose |
|---|---|
| `Registry` (per bond) | Who administers this bond's rules |
| `Participant` (per wallet) | Approved / revoked, optional expiry, jurisdiction tag |
| `ExtraAccountMetaList` | Tells Token-2022 which extra accounts the check needs |

**The claim to make:** the policy is a property of the **asset**, not of Veil.
Bypassing the Veil app and calling the token program directly still triggers it.

**The subtlety worth knowing.** Escrow accounts would break this — the escrow's
owner is a program address, which is not an approved participant, so every
settlement would fail its own transfers. Veil did **not** fix that by
whitelisting itself, which would have let it send bonds anywhere. Instead the
hook recognises an escrow **structurally**: an account is exempt only if it is
the address derived from `("vault", its own owner, this bond)` under the
settlement program.

And the exemption is **one-sided** — the counterparty must still be approved. An
escrow can never deliver to an unauthorised wallet.

**Proven by:** `tests/adversarial/hook.rs` —
`revoking_the_buyer_blocks_settlement_and_rolls_the_whole_thing_back`,
`revoking_the_seller_blocks_the_cancel_refund`,
`hook_refuses_to_run_outside_a_transfer`, each with a passing control.

**Invariants:** INV-05, INV-16, INV-17, INV-18.

---

## 9. Why the excess comes back, and what happens on expiry

### The residual

After settlement the escrow still holds the difference between the envelope and
the price — 25,000 units in the recorded run. `withdraw_confidential_escrow`
returns it, empties the sealed balance, and leaves the escrow closable. Both
escrows and the agreement then close and all deposits are refunded.

**Until this instruction existed, a confidential trade was settleable but not
terminable** — a Token-2022 account refuses to close while it holds a sealed
balance. That was the last real gap in the protocol.

### Expiry

**Expiry moves no tokens at all.** It only changes the status.

This is a deliberate design decision and a good answer to "what if compliance
blocks a refund?": if expiry also refunded, and either refund leg were vetoed by
the compliance rule, the whole instruction would fail and the trade could never
reach a terminal state. The liveness of the system would depend on the
compliance policy, which is backwards. Splitting them means expiry always
succeeds and withdrawal is a separate, per-party step.

**Invariant:** INV-19.

---

## 10. Failure and recovery cases you should be able to answer

| Question | Answer |
|---|---|
| "What if the exchange fails halfway?" | It cannot. Both transfers are one instruction; a failure means nothing was ever committed. |
| "What if the buyer never turns up?" | The agreement expires, the seller reclaims their bond. The seller never depends on the buyer. |
| "What if someone is banned mid-trade?" | The transfer fails, everything stays put, the trade expires normally, both sides recover their own property. |
| "What if a refund is blocked by compliance?" | A supervised quarantine path exists — and the administrator cannot choose the beneficiary, cannot choose the destination, and cannot withdraw. Nine adversarial tests. |
| "Can the administrator seize a sealed balance?" | **No.** They get `NothingToQuarantine`. They hold no key and the public balance is zero. |
| "Can the administrator block a withdrawal?" | **No.** `withdraw_confidential_escrow` has no pause check, deliberately: recovering your own money from a finished trade must not depend on an administrator being available or willing. |
| "What if the buyer stalls after reserving?" | **Honest answer: their money is stranded and the seller's record stays open.** Only the buyer can produce the required proofs. There is no permissionless crank and there cannot be one — that would mean someone else can prove things about your sealed balance, which is the same as it not being sealed. Recorded as a limitation, not solved. |
| "What if the buyer loses their key?" | **Unrecoverable.** No reset exists. Adding one means someone holds a master key, which recreates the custody this project exists to remove. |

The full route-by-route audit is [`TERMINAL_ROUTES.md`](./TERMINAL_ROUTES.md).
It found and fixed a real defect: `reclaim_escrow` on a prepared confidential
escrow used to fail with a raw Token-2022 error naming neither cause nor remedy,
reachable by an ordinary buyer after an ordinary expiry. It now refuses first
with `ConfidentialBalanceMustBeWithdrawnFirst`, whose message names the
instruction to call.

---

## 11. What is proven, and by which command

**Never say a number you have not just watched appear.** These are the commands.

| Claim | Command |
|---|---|
| Everything that needs no validator — 17 checks | `bash scripts/verify.sh` |
| The same plus a real confidential settlement — 21 checks | `bash scripts/verify.sh --full` |
| The web application — 75 tests, 9 suites | `cd apps/web && npm run verify` |
| 188 Rust tests | `cargo test --workspace` |
| 17 sealed-balance verifier tests | `cargo test --locked --manifest-path tools/m4-balance-verifier/Cargo.toml` |

### Measured, never estimated

| Transaction | Size | Compute |
|---|---|---|
| `settle_confidential` | **977 B** of 1,232 | **115,243 – 197,741 CU** |
| `create_quote_confidential` | 752 B | 83,459 – 140,459 CU |
| `prepare_confidential_escrow` | 570 B | 48,177 – 52,677 CU |
| `withdraw_confidential_escrow` | 526 B | 26,384 – 30,884 CU |
| Range-proof verification | 1,205 B | 200,000 CU — needs its own transaction |

**Two things to say about these numbers rather than just reading them out:**

**Compute is a range, not a point.** Runs of byte-identical code measured
`settle_confidential` across a wide band. The spread is address-search cost —
six derived addresses are searched during a settlement, each miss costs roughly
1,500 CU, and which addresses miss depends on values that are effectively
random. **Never quote the low end.** The worst observed is 2,259 CU under the
200,000 default, which is why the explicit compute-limit instruction is
load-bearing rather than cosmetic.

**The range proof cannot share a transaction.** At 1,205 B and a full 200,000 CU
it needs its own. Making the *buyer* the proof owner rather than the escrow was
forced by measurement, not preference: with the escrow the transaction
serialises to 1,237 B — **five bytes over the limit**.

That second fact is a good one to volunteer. It shows the design was driven by
measurement.

---

## 12. What you must never claim

**Read this before every conversation about the project.**

### Never say these

| Do not say | Because |
|---|---|
| "It's production ready" / "institution ready" | It is an unaudited prototype. |
| "It's audited" / "it's been reviewed" | No professional review of any kind has taken place. The automated secret scan is a control against accidents, not an audit. |
| "It's compliant" / "it's regulated" | It is compliant with nothing. "Issuer", "administrator" and "auditor" are demo roles, not legal authorities. |
| "It's live" / "it's deployed" / "it's on devnet" | **Nothing has ever been deployed to any public cluster.** Every validator is local and isolated. |
| "It's private" (unqualified) | It hides the cash amount and nothing else. Say *"the price is confidential"*, then volunteer §7's weaknesses. |
| "It's anonymous" | No anonymity claim is made anywhere. Both parties are fully public. |
| "It's USDC" / "it's a Treasury bill" | Every asset is a mock minted for a demo. |
| "We invented delivery-versus-payment" | DvP is decades-old market infrastructure. |
| "It's 100% complete" | It is a **pre-deployment release candidate**. 100% needs a public deployment and an externally reproducible live demonstration. |
| "I'm a cryptographer" / "I audited this" | You integrated well-reviewed primitives and verified the integration by execution. That is the accurate and more impressive claim. |

### Never do these

- **Never quote a number you have not just run.** Every count in this repository
  changes; the commands in §11 are the source of truth, not your memory.
- **Never quote the low end of a compute range.**
- **Never present demo data as chain activity.** The web application is a
  simulated walkthrough that sends no Solana transaction, and it labels itself
  as such on every screen. Do not narrate it as if it were live.
- **Never claim the frontend talks to the protocol.** It does not. That boundary
  is the honest headline ask, not something to gloss over.
- **Never demo on mainnet.** Never demo with real assets. Never.

### What to say instead — the honest positioning

> Veil is an experimental Solana settlement protocol that binds a seller-signed
> private price to an exact Token-2022 confidential payment, while enforcing
> eligibility and atomic asset delivery.
>
> The protocol is real and every claim about it has been executed against an
> isolated validator: 188 tests, 20 of 20 settlement claims, and three
> underpayment attacks rejected by the deployed program on the same live
> agreement that then settles correctly.
>
> The web application is a clearly labelled simulated walkthrough. It sends no
> transaction. Connecting the two needs browser-side proof generation, which is
> unbuilt — and that is the specific thing I want help with.

**That last sentence is a strength, not a weakness.** A solo founder who can
name their exact remaining boundary is more credible than one who claims not to
have any. Every experienced person in the room will know that a settlement
prototype has gaps; the only question is whether you know where they are.

---

## 13. Five questions you should be able to answer cold

1. **Why is the hook on the bond and confidentiality on the cash?** Eligibility
   is about *who may hold the security*, so it belongs on the security.
   Confidentiality is about *what you paid*, so it belongs on the cash. They
   never apply to the same token, which keeps the two hard features from having
   to interact.

2. **What does INV-22 do that the standard proofs do not?** The standard proofs
   say the payment is well formed. INV-22 says it is the *agreed amount* —
   by comparing the transfer's own reconstructed destination value against the
   price sealed into the signed agreement.

3. **Why must the seller verify the price off chain?** Building the binding
   proof needs the secret key for the first value and the unsealing factor for
   the second, both of which only the buyer holds. So the commitment is under
   the *buyer's* key and the seller cannot decrypt it. They must recompute it
   from disclosed values before signing — after which it is immutable.

4. **Why does expiry move no tokens?** So the state machine's liveness never
   depends on the compliance policy. If expiry also refunded and a refund were
   vetoed, the trade could never reach a terminal state.

5. **What is the single biggest limitation?** No public-cluster deployment —
   which is why it is a pre-deployment release candidate. The second is that the
   frontend is not connected to the protocol.
