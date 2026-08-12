# Veil DvP — Master Specification

> **Status:** living document. This is the durable, authoritative specification for the project.
> If any other document, comment or code disagrees with this file, this file wins until it is
> explicitly amended.

**Last updated:** 2026-08-12
**Target date:** 2026-08-31
**Cluster:** isolated local validators only so far. Devnet is *planned*, not done.
**Never mainnet.**

> **Implementation status, 2026-08-12.** M0–M4 are complete and this document's
> §5–§7 describe shipped behaviour, with three amendments recorded inline below:
> the confidential fallback in §7.3 is the path that was taken; §8's invariant
> count is now **22**; and §5.2's instruction table has grown. The authoritative
> account of what is *verified* is `README.md` and `docs/RELEASE_EVIDENCE.md`.

---

## 1. Disclaimer (must appear in README, UI and any demo)

Veil DvP is an **educational devnet prototype**. It is:

- **not** audited,
- **not** a securities platform,
- **not** legally compliant with any regulatory regime,
- **not** connected to real money, real securities, or real settlement infrastructure.

Every token in this system is a **mock asset minted for demonstration on a test cluster**.
The "Treasury bill" is not a Treasury bill. The "dollar" is not a dollar and is **not USDC**.
Roles such as "issuer", "eligibility administrator" and "auditor" are **demonstration roles**,
not claims of legal authority.

---

## 2. Product promise

> A buyer receives a tokenized bond **if and only if** the seller receives payment.
> Both legs settle atomically, only eligible participants can transact, quotes cannot be
> altered or replayed, and at least the cash amount is confidential.

Delivery-versus-payment (DvP) is the settlement rule that eliminates **principal risk** — the
risk that you hand over the asset and never get paid, or pay and never get the asset. In
traditional markets this is achieved with a central securities depository sitting between the
two parties. On Solana it is achieved by putting both transfers inside **one transaction that
either fully commits or fully reverts**.

---

## 3. Participants

| Role | Description | Demo authority |
|---|---|---|
| **Issuer** | Creates the mock tokenized Treasury bill and the mock settlement dollar. | Mint authority of both mocks. |
| **Dealer / seller** | Holds the bond inventory, publishes an OTC quote. | Owner of the bond source account. |
| **Investor / buyer** | Holds mock dollars, accepts a quote, receives the bond. | Owner of the cash source account. |
| **Eligibility administrator / auditor** | Approves, revokes and expires demo participants in the eligibility registry; where technically supported, holds the auditor ElGamal key that can decrypt confidential amounts. | Registry admin authority. |

These are four separate keypairs in the demo. They are **not** legal roles.

---

## 4. Assets

Both assets are **Token-2022** mints created fresh on each localnet run and once on devnet.

### 4.1 Bond token — `VBILL` (mock)

| Property | Value |
|---|---|
| Name | `Veil Mock T-Bill (DEMO)` |
| Symbol | `VBILL` |
| Decimals | `0` (bonds are whole units — no fractional bonds in the demo) |
| Extensions | `TransferHook`, `MetadataPointer`, `TokenMetadata` |
| Transfer hook | `eligibility-hook` program |
| Mint authority | Issuer |

Decimals `0` is a deliberate choice: a Treasury bill trades in whole certificates, and it removes
an entire class of rounding bugs from the settlement maths. Amounts are `u64` counts of bonds.

### 4.2 Settlement token — `VUSD` (mock)

| Property | Value |
|---|---|
| Name | `Veil Mock Settlement Dollar (DEMO)` |
| Symbol | `VUSD` |
| Decimals | `6` (matches the convention real dollar stablecoins use) |
| Extensions | `ConfidentialTransfer`, `MetadataPointer`, `TokenMetadata` |
| Mint authority | Issuer |

`VUSD` is **not USDC** and must never be labelled as such anywhere in code, docs or UI.
Amounts are `u64` in base units; `1_000_000` base units = 1 mock dollar.

**Why the hook is on the bond and confidentiality is on the cash:** eligibility is a property of
*who may hold the security*, so it belongs on the bond. Confidentiality is valuable for the
*price you paid*, so it belongs on the cash. This mirrors how real markets treat the two legs.

---

## 5. Onchain programs

### 5.1 `eligibility-hook`

A Token-2022 **transfer hook**: a program the token program calls, via CPI, on every transfer of
a mint that has the `TransferHook` extension. It can inspect the transfer and **fail** it, but it
cannot move or redirect tokens.

PDAs:

| Account | Seeds | Purpose |
|---|---|---|
| `Registry` | `["registry", bond_mint]` | Admin authority, participant count, pause flag, bump. |
| `Participant` | `["participant", registry, owner]` | Per-wallet eligibility record: status, expiry, jurisdiction tag, bump. |
| `ExtraAccountMetaList` | `["extra-account-metas", mint]` | Token-2022's required discovery account describing the extra accounts the hook needs. |

Required behaviour:

- Admin may `approve`, `revoke` and set/clear expiry on demo participants.
- A bond transfer **fails** unless both source owner and destination owner have a `Participant`
  record with status `Approved` and (if set) an expiry strictly in the future.
- Wrong, missing or substituted eligibility accounts **fail** — the hook derives every PDA itself
  and compares, it never trusts a passed-in address.
- The hook performs validation only. It holds no token authority and can never redirect assets.

### 5.2 `veil-settlement`

An Anchor program owning quote lifecycle and atomic DvP coordination.

`Quote` account state:

```
version        : u8      // schema version, bumped on layout change
quote_id       : [u8;32] // caller-chosen nonce, unique per seller
seller         : Pubkey
buyer          : Pubkey  // bound at creation; Pubkey::default() = open quote (not in MVP)
bond_mint      : Pubkey
cash_mint      : Pubkey
bond_amount    : u64     // whole bonds
cash_amount    : u64     // VUSD base units; 0 when the cash leg is confidential
cash_commitment: [u8;64] // ElGamal ciphertext commitment when confidential; zeroed otherwise
expiry         : i64     // unix seconds, exclusive
created_at     : i64
status         : QuoteStatus
terms_hash     : [u8;32] // domain-separated hash binding every economic term
settlement_mode: SettlementMode  // Public | ConfidentialCash
bump           : u8
```

Lifecycle:

```
Created ──accept──> Accepted ──settle──> Settled
   │                    │
   ├──cancel──> Cancelled
   │                    │
   └────────expire──────┴──> Expired
```

Instructions:

| Instruction | Signer | Effect |
|---|---|---|
| `initialize_config` | protocol admin | Creates the singleton `Config` PDA (admin, version, pause). |
| `create_quote` | seller | Creates `Quote` at status `Created`, computes and stores `terms_hash`. |
| `accept_quote` | buyer | `Created → Accepted`. Binds buyer if the quote was open. |
| `cancel_quote` | seller | `Created → Cancelled`. |
| `expire_quote` | anyone | `Created`/`Accepted` → `Expired` once `now >= expiry`. |
| `settle_public` | buyer (+ seller escrow authority) | Both CPIs in **one instruction**. `Accepted → Settled`. |
| `settle_confidential` | buyer | Public bond leg + confidential cash leg in one instruction, plus the INV-22 amount binding. |
| `close_quote` | seller | Reclaims rent from a terminal quote. |

**Amendment, 2026-08-12.** The shipped instruction set is sixteen, not the eight
listed above. Added since this table was written: `create_quote_confidential`
(escrows the bond and stores the cash commitment), `prepare_confidential_escrow`
(the PDA-signed `Reallocate` → `ConfigureAccount` → `Deposit` →
`ApplyPendingBalance` sequence that makes the vault confidential),
`withdraw_confidential_escrow` (the buyer recovers the residual — without it the
lifecycle could not terminate), `reclaim_escrow`, `quarantine_escrow`,
`release_quarantine` and `set_paused`. `settle_confidential_cash` was renamed
`settle_confidential`.

**Atomicity:** for `settle_public`, both `transfer_checked` CPIs happen inside a single
instruction of a single transaction. Solana executes a transaction atomically — if any
instruction returns an error, **every** account write in that transaction is discarded. There is
no partial settlement and no intermediate state an observer can act on.

### 5.3 Custody model

The settlement program uses **escrow vaults**, not open-ended delegation:

- `bond_vault` PDA `["vault", quote, bond_mint]`, authority = `Quote` PDA.
- `cash_vault` PDA `["vault", quote, cash_mint]`, authority = `Quote` PDA.

The seller funds the bond vault at `create_quote`; the buyer funds the cash vault at
`accept_quote`. Settlement moves vault → counterparty. Cancellation and expiry refund vault →
original owner.

**Why escrow rather than delegate:** an approved delegate is a standing authority over a live
wallet account that is easy to leave dangling and hard to reason about. A vault holds exactly the
quantity in question, is derived from the quote, and cannot be reused for anything else.
This directly serves invariant **#14 (no hidden custody)**.

---

## 6. Quote integrity

`terms_hash` = `SHA-256` over a domain-separated, **fixed-width** encoding of:

```
b"veil-dvp:quote:v1"      // domain separator + schema version
|| program_id             // 32B — this deployment only
|| cluster_domain         // 32B — this cluster only (replay across clusters fails)
|| quote_id               // 32B — nonce, unique per seller
|| seller || buyer        // 32B each
|| bond_mint || cash_mint // 32B each
|| bond_amount            //  8B little-endian
|| cash_amount            //  8B little-endian
|| cash_commitment        // 64B
|| expiry                 //  8B little-endian
|| settlement_mode        //  1B
```

Every field after the constant domain string is fixed-width, so the
concatenation cannot be re-partitioned and two different term sets cannot
collide. **If a variable-length field is ever added it must be length-prefixed**,
or that property is lost.

`cluster_domain` is stored in `Config` at initialization (the first 32 bytes of
the cluster genesis hash) because a Solana program cannot read the genesis hash
itself — there is no syscall for it. It is written once and immutable
afterwards, and `scripts/verify-deployment.ts` checks the on-chain value against
the real genesis hash of the cluster it connects to.

Every settle path recomputes this hash from the **accounts actually passed in** and rejects the
transaction unless it equals the stored `terms_hash`. Substituting a mint, an amount, a
counterparty, or replaying onto another cluster or another program deployment all change the hash
and therefore fail.

Uniqueness of `(seller, quote_id)` is enforced structurally: the `Quote` PDA is seeded
`["quote", seller, quote_id]`, so a duplicate nonce fails at account creation because the account
already exists.

**MVP:** the seller creates the quote onchain directly.
**Stretch (Milestone 3+):** offchain RFQ where the seller signs `terms_hash` with Ed25519 and the
program verifies via the **Ed25519 native program** using instruction-sysvar introspection. No
homemade cryptography.

---

## 7. Confidentiality

### 7.1 Verified status (2026-08-10)

The **ZK ElGamal Proof Program** (`ZkE1Gama1Proof11111111111111111111111111111`) was disabled in
June 2025 after a soundness bug, then audited by Code4rena, Least Authority, ZkSecurity, Trail of
Bits and Qedit.

**Corrected 2026-08-10.** Earlier revisions of this document asserted it was "re-enabled devnet
2026-04/05, mainnet 2026-06", sourced from comments on `solana-program/token-2022#657`. That was
never verified against a cluster and should not have been stated as fact.

What is actually true, established by invoking the program (see `docs/M4_FEASIBILITY.md`): it **is
a live, invocable builtin on devnet** as of 2026-08-10. Two things that look like evidence are
not: the program account reads `executable: true` regardless, and the feature accounts read
enable → disable → never-re-enabled on *every* cluster, which would wrongly suggest NO-GO.

**Local testing:** LiteSVM's default feature set registers the builtin, and a probe there
produces byte-identical logs to devnet (`tests/confidential/zk_probe.rs`). Risk **R2 is resolved
in the favourable direction**; what remains unmeasured is transaction size, compute and
proof-context rent.

### 7.2 Objective, in priority order

1. **Public atomic DvP** — mandatory, protect this at all costs.
2. **Confidential cash leg** — mandatory target.
3. Dual-leg confidentiality — stretch.
4. Auditor decryption — stretch.

### 7.3 Fallback if two confidential legs cannot fit one transaction

Confidential transfers require three proof-context accounts (equality, ciphertext validity, range)
that must be created, verified and closed. Combined with a transfer-hook CPI on the bond leg, two
confidential legs plausibly exceed transaction size and/or compute limits.

**If that is measured to be true, we do not fake it.** We ship: public bond leg + confidential
cash leg, both final transfers atomic if technically possible, and we document the exact measured
constraint (bytes, compute units) in `docs/LIMITATIONS.md`.

**Amendment, 2026-08-12 — this is the path that was taken, and it worked.** Both
legs do settle atomically in one instruction: `settle_confidential` serialises to
**977 B** against the 1,232-byte cap and consumes **115,243–197,741 CU** against
the 200,000 default. Two constraints were discovered by measurement rather than
predicted:

1. **The range proof cannot share the settlement transaction.** Its verification
   is 1,205 B and a full 200,000 CU, so it must be its own transaction.
2. **The proof-context authority must be the buyer, not the vault PDA.** With the
   PDA the range-proof transaction serialises to **1,237 B — five bytes over the
   limit** — because the PDA is an additional account whereas the buyer is
   already the fee payer and gets deduplicated.

A third constraint, §7.1's warning made concrete: proof **generation** must use
`solana-zk-sdk 7.0.1`. The Fiat–Shamir transcript changed between 4.0.0 and
7.0.1, so a 4.0.0 proof is rejected outright. The on-chain programs stay on 4.0.0
because they only *read* context accounts.

---

## 8. Security invariants

The non-negotiable invariants live in [`SECURITY_INVARIANTS.md`](./SECURITY_INVARIANTS.md).
Each one carries an ID, a plain-English statement, the code that enforces it and the test that
proves it. An invariant without a passing test is **not** considered implemented.

**Amendment, 2026-08-12.** There are now **twenty-two** (`INV-01` … `INV-22`),
not fifteen. Added since this section was written: INV-16 (transfer-hook
non-bypassability), INV-17 (policy-account authenticity), INV-18 (escrow does not
launder eligibility), INV-19 (safe terminal path), INV-20 (quarantine grants no
claim), INV-21 (offchain quote authenticity) and **INV-22 (exact confidential
payment binding)**.

---

## 9. Engineering rules

- **No floating point** anywhere near an amount. `u64` base units, `checked_*` arithmetic only.
- **No `unwrap()`/`expect()`/`panic!`** in program code on untrusted input — return a typed error.
- **Derive, never trust.** Every PDA is re-derived in the program and compared; `bump` is stored
  and validated, never recomputed from a caller-supplied value.
- **No mocks masquerading as features.** If something is not implemented, it is labelled
  `NOT IMPLEMENTED`, not stubbed to return success.
- **No secrets in the repo.** No keypair files, no `.env` with real values, no ElGamal secrets in
  browser console or committed files.
- **Pin everything.** Exact versions in `Cargo.toml`, `package.json`, `Anchor.toml`.

---

## 10. Pinned toolchain

Verified on this machine 2026-08-10. See `docs/ARCHITECTURE.md` §2 for compatibility reasoning.

| Component | Pinned version | Notes |
|---|---|---|
| macOS | 27.0 (arm64) | Apple Silicon |
| Rust (host tooling) | 1.97.1 | installed via rustup; not what compiles the programs |
| Rust (**build**) | 1.89.0 | `rust-toolchain.toml`; the version Anchor 1.1.2 generates and tests against |
| Solana CLI (**build**) | 3.1.10 | **see note below** |
| platform-tools | v1.52 | ships with Solana 3.1.10 |
| Solana CLI (validator) | 4.1.2 | installed alongside, used for running a local validator |
| Anchor | 1.1.2 | latest stable, released 2026-06-26 |
| `anchor-lang` / `anchor-spl` | 1.1.2 | matches CLI |
| `spl-token-2022` | 11.0.0 | first release with confidential transfers re-enabled (2026-05-08) |
| Node | 26.4.0 | preinstalled |
| npm | 11.17.0 | workspaces; no extra package manager to install |
| `@anchor-lang/core` | 1.1.2 | Anchor 1.x TS client (replaces `@coral-xyz/anchor`) |
| `@solana/kit` | 7.0.0 | current Solana JS client |
| `@solana-program/token-2022` | 0.14.1 | requires `@solana/kit` ^7 |
| `@solana/zk-sdk` | 0.5.1 | WASM proof generation |
| `@solana-program/zk-elgamal-proof` | 0.3.2 | proof program client |
| Next.js | 16.3.0 | requires Node ≥ 20.9 |
| React | 19.x | Next 16 peer range |
| LiteSVM | 0.10.0 (Rust) | the version the Anchor 1.1.2 template pins; newer 0.15.x exists but is not what Anchor validates against |

### Note on the two Solana versions

Agave **4.1.2** was installed first. Installing Anchor 1.1.2 then *switched the
active release to 3.1.10* — the `anchor` binary manages the Solana toolchain and
pulls the version it is built against. Rather than fight it, we let Anchor own
the **build** toolchain (3.1.10 / platform-tools v1.52 / rustc 1.89.0), which is
the pairing Anchor's own CI validates, and keep 4.1.2 installed for **running a
local validator**, where a newer runtime is more likely to have the ZK ElGamal
proof program enabled.

Build toolchain and runtime are genuinely separate concerns: the `.so` produced
by platform-tools v1.52 runs fine on a 4.x validator. To switch the active CLI:

```bash
agave-install init 4.1.2   # newer runtime, for the validator
agave-install init 3.1.10  # what anchor build wants
```

Verified working combination when this table was written (2026-08-10): both
programs build and the suite passed at its then-size of 16 tests. **That count
is historical and is left as written rather than edited in place** — the
current figure is 188 workspace tests, and the authority for it is
`cargo test --workspace`, not this paragraph.

---

## 11. Definition of done

Marked against the release run of 2026-08-12. A box is only ticked if it was
executed and observed, never if it merely looks true.

- [x] Fresh clone sets up from the README — `bash scripts/verify.sh` builds the
      programs from source and needs nothing outside the repository.
- [x] Programs build reproducibly — pinned toolchain, committed `Cargo.lock`,
      zero warnings.
- [x] Required tests pass, happy path **and** adversarial — 188 workspace, 17
      verifier, 72 frontend.
- [x] A real local-validator settlement succeeds — 20/20 claims.
- [x] Both settlement legs reconcile exactly — the seller decrypts exactly the
      agreed price with their own key; the buyer decrypts the residual with
      theirs; the buyer cannot read the seller's balance.
- [x] Deliberately malicious cases fail — three INV-22 attacks, a replay, a
      withdrawal replay and a premature reclaim, each rejected **by name**.
- [x] Frontend demonstrates the complete flow — a clearly labelled simulated
      settlement surface and exactly nine guided steps including underpayment
      refusal.
- [x] Transaction signatures available — every measured transaction in
      `artifacts/m4-integrated-settlement.json` carries its real signature from
      the isolated validator.
- [x] Documentation matches the implementation — reconciled in this revision.
- [x] No secrets or private keys committed — `scripts/secret-scan.sh`, run
      locally and in CI.
- [x] Unsupported features labelled, not overstated — the local-validator adapter
      reports `unavailable`; the public walkthrough is labelled simulated and
      dormant discovery URLs redirect to Create settlement.
- [ ] **Explorer links** — these require a public cluster and there is none.
- [ ] **A public-cluster deployment and an externally reproducible live
      demonstration.** This is the only substantive box left, and it is what
      separates a pre-deployment release candidate from a finished one.
- [ ] Owner can explain the product and its main security invariants — the
      material for this is `docs/HACKER_HOUSE_APPLICATION.md` and
      `docs/DEMO_VIDEO_SCRIPT.md`; whether it is true is not something a repository
      can assert.
