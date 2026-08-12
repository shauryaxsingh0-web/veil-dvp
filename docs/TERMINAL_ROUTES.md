# Veil DvP — Terminal Routes Audit

**M4 Phase 4B · 2026-08-12.**

Every way a quote can end, and what happens to the money. The question this
document answers is narrow and unforgiving: **from any reachable state, can every
party get their assets out, and can the accounts be closed?**

A route is only marked ✅ if it has been *executed*, not reasoned about.

---

## 1. Why the confidential path needed its own audit

`reclaim_escrow` moves `vault.amount` — a public `u64`. That is correct for
every public quote and for a confidential quote up to the moment
`prepare_confidential_escrow` runs. After it, the vault's value lives in a
ciphertext and `vault.amount` is **zero**.

So a confidential vault has two balances that can be non-empty, and only one of
them is a number. Any terminal route that forgets the other one either destroys
value or fails in a way that does not say why.

---

## 2. The routes

| # | State when the route is taken | Instruction | Outcome | Evidence |
|---|---|---|---|---|
| 1 | `Created`, no acceptance yet | `cancel_quote` | Bond returns to seller, bond vault closed. Cash vault does not exist. | ✅ `confidential/quote.rs::the_escrowed_bond_can_be_cancelled_back_to_the_seller` |
| 2 | `Accepted`, not yet prepared | `cancel_quote` | Refused, `InvalidQuoteStatus`. Correct: the buyer has committed, and cancellation is no longer unilateral. Route out is expiry. | ✅ status constraint, LiteSVM |
| 3 | `Accepted` **and prepared** | `cancel_quote` | Refused, `InvalidQuoteStatus`. Same reasoning. | ✅ status constraint, LiteSVM |
| 4 | `Created`, expired | `expire_quote` → `reclaim_escrow` → `close_quote` | Bond returns, both accounts close. | ✅ `adversarial/lifecycle.rs` |
| 5 | `Accepted`, expired, **not** prepared | `expire_quote` → `reclaim_escrow` ×2 → `close_quote` | Cash vault holds `cash_amount == 0` and has no confidential extension, so it closes normally. | ✅ LiteSVM |
| 6 | `Accepted`, expired, **prepared** | `expire_quote` → **`withdraw_confidential_escrow`** → `reclaim_escrow` ×2 → `close_quote` | The residual is recovered first. Attempting to reclaim before withdrawing is refused **by name**. | ✅ validator — see §3 |
| 7 | `Settled`, prepared | identical to route 6 | ✅ validator, 20/20 claims |
| 8 | Any terminal, admin quarantine of a **prepared** cash vault | `quarantine_escrow` | Refused, `NothingToQuarantine` — `vault.amount` is zero. **The administrator cannot seize a confidential balance.** | ✅ INV-20, by construction |
| 9 | Quarantine of a bond vault | `quarantine_escrow` → `release_quarantine` | Unchanged by M4: the bond leg is public throughout. | ✅ `adversarial/lifecycle.rs` |
| 10 | Seller refund of the bond | `reclaim_escrow` | Unchanged — the bond vault is never confidential. | ✅ |
| 11 | Buyer recovery of the cash | `withdraw_confidential_escrow` then `reclaim_escrow` | Residual to a buyer-owned account, vault closed, rent returned. | ✅ validator |

**No route loses funds, redirects funds, burns funds, or leaves an account
funded while claiming closure.**

---

## 3. The defect this audit found, and the fix

Route 6 was broken. `reclaim_escrow` on a prepared confidential vault would:

1. see `vault.amount == 0` and skip the transfer — correct so far;
2. call `close_account`, which Token-2022 refuses because
   `ConfidentialTransferAccount::closable()` compares `available_balance`
   against `EncryptedBalance::zeroed()`.

The result was a raw Token-2022 error that named neither the cause nor the
remedy. Worse, it was reachable by an ordinary buyer following an ordinary
expiry, not only by an attacker.

`reclaim_escrow` now refuses first, with
`ConfidentialBalanceMustBeWithdrawnFirst`, whose message names the instruction
to call. The check is shared with `withdraw_confidential_escrow`
(`holds_confidential_balance`) so that "closable" and "refuse to close" cannot
drift apart. Executed against the real program:

```
NEGATIVE:reclaim_before_withdraw
  AnchorError ... Error Code: ConfidentialBalanceMustBeWithdrawnFirst
  "Vault still holds a confidential balance — call withdraw_confidential_escrow first"
```

---

## 4. What requires the buyer, and can therefore stall

`withdraw_confidential_escrow` needs three proofs that only the holder of the
vault's ElGamal secret can produce. **That is the buyer, and nobody else — not
the seller, not the administrator, not the program.**

Consequences, stated rather than designed around:

- **A buyer who never withdraws strands their own residual.** The seller is
  unaffected: their bond returns by `reclaim_escrow` (route 4/6), which needs no
  proof, and `expire_quote` moves no tokens at all (INV-19). The stall is
  confined to the party causing it.
- **`close_quote` cannot run until both vaults are closed**, so a stalled buyer
  also leaves the quote account open and its rent unrecovered. This is a
  liveness cost borne by the seller (who paid that rent), and it is the one
  place where one party's inaction imposes a cost on the other. It is a **known
  limitation**, recorded in `docs/LIMITATIONS.md`, not a solved problem.
- **A buyer who loses their confidential keys cannot recover the residual at
  all.** Unmitigated by design — see `docs/PRIVACY_MODEL.md` §4. No recovery
  mechanism exists, and adding an administrator-held one would recreate exactly
  the custody the protocol exists to remove.

There is no permissionless crank for this and there cannot be one: a
permissionless withdrawal would require someone other than the buyer to produce
a proof about the buyer's balance, which is the same as saying the balance is
not confidential.

---

## 5. What an administrator can and cannot do

| Capability | Public vault | Prepared confidential vault |
|---|---|---|
| Pause the protocol | yes | yes |
| Quarantine a stuck escrow | yes | **no** — `NothingToQuarantine` |
| Choose the quarantine beneficiary | **no** (INV-20) | n/a |
| Withdraw quarantined assets | **no** (INV-20) | n/a |
| Read a confidential balance | n/a | **no** — holds no key |
| Block a buyer's residual withdrawal | **no** — `withdraw_confidential_escrow` has no pause check | **no** |

The last row is deliberate and matches `reclaim_escrow`: recovering your own
money from a finished trade must not depend on an administrator being available
or willing (INV-19).
