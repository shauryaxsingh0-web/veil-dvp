# Veil DvP — Privacy Threat Model and Key Custody Design

**M4 Phase B · Rev 1 · 2026-08-11.**

This document decides *who holds which secret* in a confidential cash leg, and
states plainly what an observer can still see. It is the design gate between
Phase A (feasibility, complete — `docs/M4_FEASIBILITY.md`) and Phase C
(implementation).

**No anonymity claim is made anywhere in this document.** Veil hides *one thing*:
the cash amount. Everything in §5 remains public.

Every claim marked **proven** was executed against a real validator by
`scripts/run-m4-split-authority.sh`; evidence in
`artifacts/m4-split-authority.json`.

---

## 1. What is being protected, and from whom

The asset under protection is the **cash amount of a settled trade** — the price
paid for the bond. Not the fact that a trade happened, not who traded, not when.

| # | Actor | Capability assumed | What they must NOT learn or do |
|---|---|---|---|
| 1 | **Buyer** | Owns the cash. Holds the cash vault's ElGamal + AES keys. Generates proofs. Signs settlement. | Must not be able to take delivery of the bond without paying. Must not move vault tokens unilaterally. |
| 2 | **Seller** | Owns the bond. Holds the destination account's confidential keys. | Must not learn the buyer's *remaining* vault balance. Must not receive the bond without payment. |
| 3 | **Public observer** | Reads every account and transaction, forever. | Must not learn the cash amount. |
| 4 | **Auditor** (optional) | Holds an auditor ElGamal key registered on the mint. | Sees amounts **by design**, for the mints they audit. Must not gain transfer authority. |
| 5 | **Veil settlement program** | Signs for the quote PDA. Moves both legs. | Must not be able to read any confidential amount. Must not hold or store secret key material. |
| 6 | **Registry administrator** | Approves/revokes participants; can pause. | Must not learn amounts. Must not move or seize assets. |
| 7 | **Compromised frontend / relayer** | Sees everything the browser sees; can alter unsigned data. | Must not alter bound quote terms. Must not exfiltrate usable key material. |
| 8 | **Malicious counterparty** | Either side, acting adversarially with valid credentials. | Must not settle on altered terms, replay, or take one leg without the other. |

### Trust assumptions, stated rather than implied

- **Token-2022 and the ZK ElGamal Proof program are trusted.** Veil verifies no
  cryptography itself and implements none.
- **The buyer's client is trusted with the buyer's own secrets.** Nothing can fix
  a buyer whose own machine is compromised — but §2 limits the blast radius to
  that buyer's own funds.
- **The registry admin is trusted for eligibility only.** This is already
  recorded as a limitation (`docs/LIMITATIONS.md`) and is unchanged by M4.

---

## 2. The chosen design — split authority

Three roles that a naive design would collapse into one are held by three
different parties:

| Role | Held by | Rationale |
|---|---|---|
| **Token authority** over the cash vault | the **quote PDA**, signed by `veil-settlement` | INV-14: escrow, never an open-ended delegate |
| **Confidential keys** (ElGamal + AES) for the cash vault | the **buyer** | the buyer already owns the cash being committed |
| **Proof generation** | the **buyer** | proofs require the ElGamal secret; only the key holder can produce them |
| Confidential keys for the destination | the **seller** | only the seller should read what they received |
| Secret key material held by the program | **none** | there is nothing to steal from, or subpoena out of, the protocol |

The one-line summary: **the program can move the cash but cannot read it; the
buyer can read the cash but cannot move it alone.**

### Proven, by execution

| # | Claim | Result | Evidence |
|---|---|---|---|
| 1 | A PDA-owned confidential account can be keyed to a *different* party | **holds** | vault `elgamal_pubkey` == buyer's key |
| 2 | The buyer can read the vault | **holds** | decrypts to 300.000000 then 174.750000 |
| 3 | The program holds no key material | **holds** | structural — it never receives a secret |
| 4 | The key holder **cannot move alone** | **holds** | buyer signing directly → `0x4 OwnerMismatch` |
| 5 | The authority **cannot use foreign proofs** | **holds** | PDA + attacker-generated proofs → `0x1a ConfidentialTransferElGamalPubkeyMismatch` |
| 6 | The program **can** move with the buyer's proofs | **holds** | accepted: 606 B, 10 accounts, 3 writable, 19,418 CU |
| 7 | Balances reconcile under the right keys | **holds** | vault 174.750000, destination 125.250000 |
| 8 | The destination is **unreadable by the buyer** | **holds** | buyer's AES key on the seller's balance → `None` |
| 9 | No delegate exists on any account | **holds** | `delegate` unset on vault and destination throughout |

Claims 4 and 5 are the load-bearing ones. Together they show the split is not
merely *permitted* by Token-2022 but *enforced* by it: neither half of the split
is sufficient alone.

### A measured constraint that shaped the design

The proof contexts are **the buyer's**, not the program's. This was forced by
measurement, not preference: with the vault PDA as context authority, the
range-proof verification transaction serialises to **1,237 bytes — five bytes
over the 1,232-byte limit**, because the PDA is an additional account whereas the
buyer is already the fee payer and gets deduplicated.

Making the buyer the context authority is also the better design on its own
merits: the buyer funds the context rent and reclaims it, and the program needs
no authority over anything it does not have to touch.

---

## 3. Alternatives considered

Judged on: no hidden token custody, no trusted central secret holder, and
demonstrable before 2026-08-31.

| Design | Hidden custody? | Central secret holder? | Demonstrable? | Verdict |
|---|---|---|---|---|
| **Split authority** (chosen) | **No** — escrow PDA, no delegate | **No** — buyer and seller hold their own | **Yes** — proven end to end | **Chosen** |
| Protocol-operated custodian | No token custody, but the operator can decrypt **every** trade | **Yes** — one key compromises all historical amounts | Yes | Rejected — recreates the trusted intermediary the project exists to remove |
| Shared / threshold key (MPC) | No | Distributed, but still an external quorum with liveness and setup burden | Not before the deadline | Rejected — cost and complexity unjustified for a hackathon prototype; revisit if a real auditor quorum is ever required |
| Trusted execution service (TEE) | No | **Yes** — the enclave operator and its attestation chain | Not credibly | Rejected — moves trust into hardware and a vendor, and cannot be honestly demonstrated here |
| Per-trade user-controlled privacy key | No | No | Yes | **Partially adopted** — see below |

**On per-trade keys.** A fresh ElGamal key per trade would unlink a buyer's
trades from one another. It is *not* adopted for M4 because the CLI-compatible
derivation this project verified against (`spl-token-cli 5.6.1`) hardcodes an
empty public seed, so one key per wallet is what the surrounding tooling
produces. The SDK itself imposes no such convention —
`derive_confidential_keys(signer, public_seed)` takes a caller-chosen seed — so
per-trade keying is a **one-line change** once Veil owns its own client. Recorded
as future work rather than claimed.

---

## 4. Security and liveness consequences

### Security

- **No hidden custody.** The vault is `PDA(["vault", quote, mint])` with the
  quote PDA as token authority. No delegate is ever granted — asserted, not
  assumed, in the proof run and pinned as a test.
- **Compromising the program does not reveal amounts.** There is no secret to
  extract. An attacker who fully controls `veil-settlement` still cannot decrypt
  a single balance.
- **Compromising the buyer reveals only that buyer's own trades.** Keys are
  per-wallet, so the blast radius is one participant. It does **not** extend to
  the seller's received amounts (claim 8).
- **A stolen proof set is useless against a different account.** Proof contexts
  bind to the source's ElGamal key and the source ciphertext; claim 5 is exactly
  this attack, rejected.
- **Replay is blocked twice over**: by the quote status machine (INV-06) and,
  independently, by the confidential source state — the equality proof commits to
  the vault ciphertext that the first settlement replaces
  (`ConfidentialTransferBalanceMismatch`).

### Liveness

- **A buyer who refuses to prepare proofs stalls their own trade, and only
  their own.** This is a liveness failure, not a theft: the bond stays escrowed,
  the quote expires, and `expire_quote` → `reclaim_escrow` returns the seller's
  bond. INV-19 guarantees expiry moves no tokens and so never depends on the
  buyer, the compliance policy, or any proof.
- **A buyer who loses their confidential keys cannot recover the vault's
  confidential balance.** The tokens are not destroyed — but the *confidential*
  portion cannot be withdrawn without the AES/ElGamal keys, because
  `WithdrawConfidentialTokens` requires them. **This is a real, unmitigated
  risk** and is recorded in `docs/LIMITATIONS.md` rather than designed around.
- **Proof contexts are ephemeral and buyer-owned.** If a settlement never
  happens, the buyer closes them and reclaims 8,539,920 lamports. Nothing is
  stranded in the protocol.

---

## 5. What remains public — the honest inventory

Veil hides the **cash amount** and nothing else. Every item below is visible to
any observer, permanently:

1. **Wallet and token-account addresses** — buyer, seller, both vaults, the
   destination, and the quote PDA.
2. **Token mints** — which bond and which cash instrument. The bond mint alone
   frequently identifies the security being traded.
3. **Transaction timing** — creation, acceptance and settlement slots, to the
   second.
4. **The entire bond leg** — the bond mint, the quantity, and both parties. The
   bond amount is a plain `u64` in a public `transfer_checked`.
5. **Proof-context creation and closure** — four settlement contexts appear,
   then vanish: the three standard transfer contexts plus Veil's INV-22 exact-
   payment binding context. Their sizes and rent identify the operation as a
   confidential transfer.
6. **The fact that a confidential transfer occurred**, and that it was a Veil
   settlement.
7. **Compliance state** — registry membership and approval status of both
   parties.

### What is inferable in practice

This is where an honest model has to go further than "the ciphertext is secure":

- **The bond quantity is public and the price is not, but they are linked.**
  Anyone who knows the market price of the bond at that slot can estimate the
  cash amount to within a spread. For a liquid instrument this makes the
  confidentiality **weak in practice**, however strong the cryptography.
- **Repeat trading reveals structure.** Same buyer, same seller, same mint, same
  size, at regular intervals — the amount adds little once the pattern is
  visible.
- **Balance deltas leak.** The vault's *public* balance is visible before and
  after a deposit into the confidential balance, so the amount *available* to be
  spent confidentially is often known even when the amount actually spent is not.
- **A single confidential transfer out of a freshly funded vault reveals almost
  everything.** If the buyer deposits exactly the trade amount and immediately
  settles, the deposit is public and equals the hidden amount.

Veil's behavioural mitigation is the **public cash reserve**: a visible envelope
above the private agreed payment. The seller receives only the private amount
and the unused balance returns to the buyer. Setting the reserve equal to the
payment reveals the supposedly private value, so the interface explains the
difference but does not pretend this metadata leak is solved cryptographically.

---

## 6. What this design does not do

- It does **not** provide anonymity, unlinkability, or metadata privacy.
- It does **not** hide the bond leg. That is deliberate: the hook enforces
  eligibility on the bond, and a confidential bond would defeat it.
- It does **not** protect against a compromised buyer client.
- It does **not** yet use per-trade keys (§3).
- It does **not** include an auditor key in the M4 implementation. The Token-2022
  mint supports `auditor_elgamal_pubkey`, and the proof generation path accepts
  one; Veil sets it to `None` and passes no auditor ciphertexts of consequence.
  Enabling it is future work, and doing so means **the auditor can decrypt every
  amount on that mint** — a capability, not a monitoring convenience.
