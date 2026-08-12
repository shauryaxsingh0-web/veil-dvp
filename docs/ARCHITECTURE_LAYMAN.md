# Veil, with no jargon at all

This document explains the whole system without using a single technical term
that is not immediately defined. If you can read this, you can follow the rest
of the documentation.

It is deliberately the *only* document in this repository that makes no
assumptions about you. Everything else assumes you know what a Solana
transaction is.

---

## 1. The situation

You own a bond. I want to buy it. We have agreed a price privately.

Now one of us has to move first, and whoever moves first can be robbed. If I
pay first, you might keep my money. If you send the bond first, I might keep the
bond. There is no version of "we both do it at the same time" that two strangers
can actually arrange between themselves.

The traditional answer is to hire a referee. A large institution holds both the
bond and the money, checks that both are really there, and swaps them in a
single motion. Nobody has to trust anybody except the referee.

That works. It also means the referee has to exist, be paid, be open for
business, and be trusted.

**Veil replaces the referee with a rule the computer cannot break.**

---

## 2. The one idea everything rests on

Solana is a shared public computer. When you ask it to do something, you send it
a **transaction** — a list of steps.

Solana has a property that matters enormously here:

> **Either every step in a transaction happens, or none of them do.**

Not "usually". Not "we fix it up afterwards". If any step fails, Solana throws
away every change the whole transaction made, as if it had never been attempted.

So: put "give the bond to the buyer" and "give the money to the seller" in the
**same transaction**, and the problem is solved. There is no moment where one
has happened and the other has not. There is nothing to go wrong in between,
because there is no in between.

That is the whole trick. Everything else in Veil exists to make that trick safe
to use with real financial rules.

---

## 3. The three extra problems

Atomic swapping alone is not a settlement system. Three things are missing.

### Problem one: not everyone is allowed to own this bond

Real securities have rules about who may hold them. A settlement system that
lets anyone hold anything is not usable by an institution.

**How Veil solves it.** The bond itself carries a rule. Every time the bond
moves — in any way, by anyone, using any software — the computer stops and asks
a small program: *is this transfer allowed?* If the answer is no, the transfer
fails.

The important word is **itself**. The rule is not part of Veil's app. Somebody
who ignores Veil entirely and moves the bond directly still gets stopped,
because the rule lives on the bond, not on the app. A rule only your own app
enforces is not a rule; it is a suggestion.

That small program can only say yes or no. It cannot take the bond, redirect it,
or change the amount. It gets told what is happening and gets a veto. Nothing
else.

### Problem two: the price is nobody else's business

On a public ledger everything is visible forever. If every trade's price is
public, every competitor knows your margins.

**How Veil solves it.** The money side is stored as a **sealed number** — a
value that has been scrambled with a key. Anyone can see that a sealed number
exists. Only the key holder can read it.

The clever part is that the computer can still do arithmetic on sealed numbers
without unsealing them, and can still be convinced that the arithmetic was
honest. That last part is what a **proof** is: a small piece of evidence that a
statement about hidden numbers is true, which convinces you without revealing
the numbers.

### Problem three — and this is the one Veil is really about

Here is the trap, and it is not obvious.

The standard proofs that come with sealed money answer questions like:

- does the payer actually have this much?
- are the sealed numbers internally consistent?
- is anything secretly negative? (Negative money would be counterfeiting.)

Those are all necessary. **And not one of them says the buyer paid the price
that was agreed.**

So a buyer can produce a payment that is perfectly, provably, mathematically
valid — and simply smaller than the agreed price. Every check passes. The bond
is delivered. The seller finds out later, when they unseal what they were
actually paid.

That is not a privacy problem. That is the settlement system failing at its one
job.

**How Veil solves it.** When the seller writes the agreement, the agreed price
is sealed into it and locked. Later, when the buyer tries to settle, Veil
demands one extra proof: evidence that *the money about to be paid* is the same
amount as *the price sealed in the agreement*. Not similar. The same.

Veil then does something you might not expect: it does not take the buyer's word
for which payment the proof is about. It reconstructs the payment from the
transfer being submitted right now, and compares. Without that step, a buyer
could hand over a proof that is entirely truthful about *some other payment*.

This rule is called **INV-22** everywhere else in this repository, and it is the
single thing this project contributes that did not already exist.

---

## 4. Walking through an actual trade

Nine steps. This is exactly what the guided demo shows.

**Before anything.** Both institutions have already been approved to hold this
particular bond. They have negotiated a price privately — by phone, by chat,
however such desks already work. Veil does not find you a counterparty and does
not suggest a price.

**1 · The seller creates the settlement.** They state what they are selling, to
whom, how much, and by when. The bond leaves their account immediately and goes
into a locked account belonging to this one trade and nothing else. The price is
written down only as a sealed number.

**2 · The buyer is checked.** Are they allowed to hold this bond?

**3 · The buyer confirms.** They accept the terms and move cash into a second
locked account for this trade.

Here is a detail worth understanding, because it looks strange. The buyer
deliberately puts in **more than the price** — a rounded envelope, not the exact
figure. The size of that envelope is public. If it were exactly the price, the
public envelope would give the private price away. So the envelope is a
deliberately uninformative number, and the difference comes back later.

**4 · Funds are reserved privately.** The cash in the locked account is
converted from a visible number into a sealed one.

**5 · Someone tries to underpay.** The demo does this on purpose, because a
protection nobody watches fail is not evidence. A payment smaller than the
agreement is submitted, with complete and genuinely valid proofs. **It is
refused, and nothing moves.**

**6 · The correct exchange succeeds.** In one indivisible step, the bond goes to
the buyer and the payment goes to the seller.

**7 · Both sides receive what they agreed.** The seller unseals what they were
paid, using their own key, and it is exactly the agreed price. Nobody else can
read it — not even the buyer can read the seller's balance.

**8 · Unused funds are returned.** The buyer takes back the difference between
the envelope and the price.

**9 · The accounts close.** The temporary locked accounts and the trade record
are closed, and the deposits paid to create them are refunded.

---

## 5. Who can see what

This is the part most worth being precise about, because it is the part most
easily overstated.

**Anyone in the world can see, permanently:**

- both institutions' account addresses;
- which bond was traded, and **how many** — the bond side is fully public;
- the exact second it happened;
- that the payment was a sealed one;
- both parties' approval status.

**Only the seller can see:** what they were paid.

**Only the buyer can see:** their own remaining balance.

**A supervisor could see everything** — but only if a supervisor key had been
registered on the money when it was created. **In this build, no such key
exists.** That is a deliberate off switch, because such a key can read *every*
amount forever, which is a power rather than a convenience.

### Where this is genuinely weak, said plainly

The number of bonds is public and the price is not. But those two are related.
Anyone who knows roughly what that bond was worth at that moment can work out
roughly what was paid.

For a widely-traded bond, that makes the privacy **weak in practice, however
strong the mathematics is.** Veil hides the exact figure. It does not hide the
neighbourhood.

There is a second leak worth knowing: if the buyer puts in an envelope exactly
equal to the price and settles immediately, the public envelope reveals the
private price. Avoiding that is a matter of how you use it, and Veil does not
force you.

---

## 6. What happens when things go wrong

A settlement system is judged on its bad days, not its good ones.

**The buyer never turns up.** The agreement expires. Expiry deliberately moves
no money at all — it only marks the trade as over. The seller then takes their
bond back in a separate step. The seller is never stuck waiting on the buyer.

**Something fails during the exchange.** Nothing moves. Not "it gets reversed" —
it never happens in the first place.

**Someone is banned mid-trade.** The bond cannot move to or from them, so the
exchange fails and everything stays where it was. The trade then expires
normally and both sides recover their own property.

**A party becomes permanently unable to receive their refund** because of a
compliance decision. There is a supervised recovery path — but the supervisor
cannot choose who gets the assets, cannot choose where they go, and cannot take
them. Those three restrictions are what stop a recovery mechanism from becoming
a back door.

**The buyer walks away after reserving funds.** This one is a genuine
limitation, not a solved problem. Only the buyer can retrieve their own sealed
money, because only the buyer holds the key. If they never do, their money sits
there and the seller's trade record cannot be tidied away. Nobody else can do it
for them — and nobody ever could, because "someone else can retrieve your sealed
money" and "your money is sealed" cannot both be true.

**The buyer loses their key.** Their sealed balance is unrecoverable. There is
no reset. Adding one would mean somebody else held a master key, which is
exactly the arrangement this project exists to remove.

---

## 7. What this is, and what it is not

**It is:** an unaudited experiment, run entirely on a private test computer, using
pretend assets, built by one person, in order to find out whether a specific
settlement guarantee can be made real. It works, and every claim about it has
been executed and watched rather than reasoned about.

**It is not:** audited, deployed anywhere public, legally compliant, connected to
any real money or any real security, or ready for anyone's actual business. The
"Treasury bill" is not a Treasury bill. The "dollar" is not a dollar.

Nothing has ever been sent to the public Solana network. Every test runs on a
private copy that is created and destroyed by the test itself.

---

## 8. If you only remember four things

1. **Both sides move together or neither moves**, because the computer discards
   incomplete work rather than repairing it.
2. **The rule about who may hold the bond lives on the bond**, so ignoring the
   app does not get you around it.
3. **Standard sealed-money proofs do not check that you paid the agreed price.**
   Veil adds the check that does, and that is the contribution.
4. **The price is hidden; almost nothing else is** — and for a liquid bond the
   public quantity narrows the hidden price considerably.

---

Next, in increasing order of technical depth:
[`FOUNDER_WALKTHROUGH.md`](./FOUNDER_WALKTHROUGH.md) maps every step above to the
code that implements it · [`ARCHITECTURE.md`](./ARCHITECTURE.md) is the full
system design · [`INV22_DESIGN.md`](./INV22_DESIGN.md) derives the exact-payment
proof from first principles.
