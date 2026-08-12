# Veil DvP — Architecture

> Experimental isolated-local-validator prototype. Unaudited. All assets are mocks.

---

## 1. The problem, in one paragraph

If you sell me a bond and I pay you, one of us has to go first. Whoever goes
first carries **principal risk**: the risk that the other side takes the value
and vanishes. Traditional markets solve this with a central securities
depository that holds both sides and swaps them simultaneously — that swap is
called **delivery versus payment**. It requires trusting an institution.

Solana gives us the same guarantee without the institution, because a Solana
**transaction is atomic**: every instruction in it succeeds, or the runtime
discards every account write it made. Put both transfers in one transaction and
"both or neither" stops being a promise and becomes a property of the machine.

---

## 2. Why these component versions

| Constraint | Consequence |
|---|---|
| Anchor 1.1.2 manages its own Solana toolchain | Installing Anchor switched the active Solana release from 4.1.2 to **3.1.10**. We let Anchor own the build toolchain rather than fight it — that pairing is what Anchor's CI validates. |
| Anchor 1.x trimmed its `solana_program` re-export shim | `anchor_lang::solana_program::hash` no longer exists. SHA-256 comes from `solana-sha256-hasher` directly. This is the kind of thing that makes a 2024 tutorial fail to compile. |
| Anchor 1.x defaults to **Rust + LiteSVM** tests, not TypeScript/Mocha | The primary suite is Rust. TypeScript is used for the client, the frontend, and the confidential flows where the proof SDK is JS-only. |
| `anchor-spl` 1.1.2 depends on `spl-token-2022-interface` ^2, not `spl-token-2022` ^11 | Program code uses the lightweight *interface* crates. The heavyweight `spl-token-2022` crate is a client/test dependency only. |
| The ZK ElGamal proof program was disabled 2025-06 | **Verified by invocation 2026-08-10: it is live on devnet.** Do not infer this from feature accounts (they read "never re-enabled" on every cluster) or from `executable: true`. See `docs/M4_FEASIBILITY.md`. |
| LiteSVM does not model native-program feature gates the way a validator does | Confidential tests run against a validator or devnet, not LiteSVM. |

---

## 3. System map

```
┌──────────────────────────────────────────────────────────────────────┐
│  apps/web  ·  Next.js 16 + React 19                                  │
│  overview │ settlements │ create │ how-it-works │ guided demo        │
└───────────────┬──────────────────────────────────────────────────────┘
                │  the typed VeilAdapter boundary (lib/adapter/)
                │  demo · deterministic   |   local-validator · NOT WIRED
                │
                │  NOTE: no chain connection exists today. Wiring the real
                │  adapter needs browser proof generation — solana-zk-sdk
                │  7.0.1 compiled to WebAssembly — because the 4.0.0 family
                │  the programs pin cannot produce accepted proofs.
                ▼
╔══════════════════════════════════════════════════════════════════════╗
║  SOLANA (isolated local validator; no public deployment)             ║
║                                                                      ║
║  ┌────────────────────────┐         ┌──────────────────────────────┐ ║
║  │  veil-settlement       │         │  eligibility-hook            │ ║
║  │  ─────────────────     │         │  ─────────────────           │ ║
║  │  Config   (singleton)  │         │  Registry     (per mint)     │ ║
║  │  Quote    (per trade)  │         │  Participant  (per wallet)   │ ║
║  │  vaults   (per quote)  │         │  ExtraAccountMetaList        │ ║
║  └───────────┬────────────┘         └──────────────▲───────────────┘ ║
║              │ CPI: transfer_checked ×2            │ CPI (hook)      ║
║              ▼                                     │                 ║
║  ┌──────────────────────────────────────────────────┴──────────────┐ ║
║  │  Token-2022                                                     │ ║
║  │  VBILL mock bond  — TransferHook ext                            │ ║
║  │  VUSD  mock cash  — ConfidentialTransfer ext                    │ ║
║  └───────────────────────────┬─────────────────────────────────────┘ ║
║                              │ CPI (confidential leg only)           ║
║                              ▼                                       ║
║              ┌──────────────────────────────────┐                    ║
║              │  ZK ElGamal Proof Program        │                    ║
║              │  equality · validity · range     │                    ║
║              └──────────────────────────────────┘                    ║
╚══════════════════════════════════════════════════════════════════════╝
```

---

## 4. Account / PDA map

### `veil-settlement` (`Bc5EE7Ctgi6xL3y4xTUwaDCBWsBTHKCJmaJx3c2jj6Jd`)

| Account | Seeds | Owner | Notes |
|---|---|---|---|
| `Config` | `["config"]` | program | Singleton. Admin, `cluster_domain`, pause flag, counters. |
| `Quote` | `["quote", seller, quote_id]` | program | The trade. Seeding by `(seller, quote_id)` makes a duplicate nonce structurally impossible. |
| `bond_vault` | `["vault", quote, bond_mint]` | program (authority = `Quote` PDA) | Escrow, funded by seller at `create_quote`. |
| `cash_vault` | `["vault", quote, cash_mint]` | program (authority = `Quote` PDA) | Escrow, funded by buyer at `accept_quote`. |

### `eligibility-hook` (`Bn2RkCrgNpEQMavpvk8CwXw7NRX4wEgccUtQDJxAYHFV`)

| Account | Seeds | Owner | Notes |
|---|---|---|---|
| `Registry` | `["registry", mint]` | program | Per-mint. Eligibility for one security must not imply eligibility for another. |
| `Participant` | `["participant", registry, owner]` | program | Status, expiry, jurisdiction tag. Revocation sets a flag; it never closes the account, so a revoked wallet stays distinguishable from an unregistered one. |
| `ExtraAccountMetaList` | `["extra-account-metas", mint]` | program | Seed string mandated by `spl-transfer-hook-interface`. Lets any wallet discover which extra accounts a transfer of this mint needs. |

**The rule that makes this safe:** the program derives every PDA itself and
compares against what was passed in. It never trusts a supplied address. Stored
canonical bumps are reused rather than recomputed, because a caller can supply a
non-canonical bump that still produces a valid-looking address (INV-11).

---

## 5. Why escrow vaults rather than delegated authority

Two ways to let a settlement program move a user's tokens:

1. **Delegate** — the user approves the program as a delegate on their live
   token account for some amount.
2. **Escrow vault** — the user transfers exactly the traded quantity into a
   program-owned account derived from the quote.

We use escrow. A delegate is a standing authority over a *live wallet* that is
easy to leave dangling after a cancelled trade and hard to reason about when a
user has several open quotes. A vault holds exactly the quantity in question,
is derived from one specific quote, cannot be reused for anything else, and is
closed when the quote reaches a terminal state. That is invariant **INV-14 (no
hidden custody)** expressed as a design choice rather than a promise.

The cost is two extra token accounts per quote and their rent, reclaimed by
`close_quote`. For a settlement system that is the right trade.

---

## 6. Settlement sequence — public DvP

```
seller                    veil-settlement                 buyer
  │                              │                          │
  │──create_quote───────────────▶│                          │
  │   • Quote PDA @ Created      │                          │
  │   • terms_hash computed      │                          │
  │   • bond → bond_vault        │                          │
  │                              │◀──────────accept_quote───│
  │                              │   • status = Accepted    │
  │                              │   • cash → cash_vault    │
  │                              │                          │
  │                              │◀──────────settle_public──│
  │                              │                          │
  │            ┌─────────────────┴──────────────────┐       │
  │            │  ONE INSTRUCTION, ONE TRANSACTION  │       │
  │            │                                    │       │
  │            │  guards:                           │       │
  │            │   status == Accepted      (INV-06) │       │
  │            │   now < expiry            (INV-07) │       │
  │            │   recomputed hash == stored(INV-03)│       │
  │            │   vaults are derived PDAs (INV-08) │       │
  │            │   dests are bound ATAs    (INV-09) │       │
  │            │                                    │       │
  │            │  CPI 1: bond_vault → buyer ATA     │       │
  │            │         └─ Token-2022 calls the    │       │
  │            │            eligibility hook, which │       │
  │            │            can veto here  (INV-05) │       │
  │            │  CPI 2: cash_vault → seller ATA    │       │
  │            │                                    │       │
  │            │  status = Settled                  │       │
  │            │  emit SettlementExecuted           │       │
  │            └─────────────────┬──────────────────┘       │
  │                              │                          │
  │◀──────receipt────────────────┼──────────receipt────────▶│
```

**If CPI 2 fails, CPI 1 is undone.** Not compensated, not rolled back by our
code — *never committed in the first place*. The runtime discards the whole
transaction's writes. This is the single most important sentence in the project.

---

## 7. What the transfer hook can and cannot do

Token-2022 calls the hook **during** the transfer, after balances are staged.
The hook receives the source account, mint, destination account, source
authority, an amount, and whatever extra accounts the `ExtraAccountMetaList`
declared.

It can: read those accounts, and return an error, which fails the transfer and
therefore the whole transaction.

It cannot: move tokens, mint, burn, change the destination, or alter the amount.
It is handed information and a veto — nothing else.

The practical consequence for eligibility: the hook is not an add-on the
settlement program chooses to call and could forget to. It is invoked by
Token-2022 itself on **every** transfer of that mint, including transfers that
have nothing to do with Veil DvP. That is what makes it a property of the asset
rather than a property of our program.

---

## 7b. The eligibility policy, as built (Milestone 2)

**Policy model.** A per-mint allowlist keyed on the **owner of the token
account**, with optional expiry and explicit revocation. Both ends of every
transfer must be authorised. Keying on the owner rather than the signing
authority matters: a delegate can move someone else's tokens, and eligibility is
a property of the holder.

**PDAs.** `Registry["registry", mint]` · `Participant["participant", registry, owner]` ·
`ExtraAccountMetaList["extra-account-metas", mint]` (seeds mandated by
`spl-transfer-hook-interface`).

**The ELAM recipe.** Token-2022 passes five fixed accounts (source, mint,
destination, authority, validation). Our recipe adds three more:

| # | Account | Derivation |
|---|---|---|
| 5 | `registry` | PDA(hook, `["registry", mint]`) |
| 6 | `source_participant` | PDA(hook, `["participant", registry, source.owner]`) |
| 7 | `destination_participant` | PDA(hook, `["participant", registry, destination.owner]`) |

Entries 6 and 7 use `Seed::AccountData` to read the 32-byte owner field at
offset 32 of a token account, and reference account index 5 — resolution is
ordered, so later entries may depend on earlier ones.

### How escrow avoids breaking DvP

A hook on the bond mint fires inside settlement CPIs too. The seller→escrow and
escrow→buyer legs would fail, because the vault's owner (the `Quote` PDA) is not
a registered participant.

We did **not** solve this by whitelisting the settlement program — that would let
it send bonds anywhere. Instead the hook recognises a vault *structurally*:

```
exempt(account) ⟺ account == PDA(["vault", account.owner, mint], settlement_program)
```

That set is exactly the vaults the settlement program can sign for. The
exemption is **one-sided** — the counterparty must still be an approved
participant — so an escrow can never deliver to an unauthorised wallet. Proven
by `revoking_the_buyer_blocks_settlement_and_rolls_the_whole_thing_back`.

The hook duplicates the settlement program's `"vault"` seed rather than taking a
build dependency on it, so it stays independently deployable;
`tests/unit/seed_parity.rs` asserts the two constants cannot drift apart.

### Two layers reject spoofed accounts

Token-2022 v10 resolves the ELAM recipe **itself** and rejects a mismatched
extra account with `AccountResolutionError::IncorrectAccount` before the hook is
invoked. Our hook independently re-runs `check_account_infos`. Layer one
pre-empts layer two for ordinary transfers; layer two is defence in depth against
a change in Token-2022's behaviour, not a reachable path today.

### Non-bypassability

The hook checks `TransferHookAccount.transferring` on both token accounts.
Token-2022 sets that flag only for the duration of a real transfer, so invoking
`execute` directly fails with `ProgramCalledOutsideOfTransfer`. Without it the
hook would be a free eligibility oracle callable with arbitrary accounts.

### Threat model — what M2 does and does not stop

| Attack | Outcome |
|---|---|
| Bypass the UI, call Token-2022 directly | Blocked — the policy lives on the asset |
| Unapproved sender or recipient | Blocked, exact error, balances unchanged |
| Revoked or expired participant | Blocked |
| Substituted participant record or foreign registry | Blocked by Token-2022's ELAM resolution |
| Omitted compliance accounts | Blocked |
| Call the hook directly to probe eligibility | Blocked |
| Use an escrow vault to launder bonds to an unapproved wallet | Blocked — one-sided exemption |
| Hook veto mid-settlement leaving the cash leg committed | Impossible — transaction atomicity |
| A **compromised registry admin** | **Not defended.** The admin can approve anyone. This is a demo registry, not a governance system. |
| A malicious `settlement_program` value at registry init | Not defended, but the field is immutable after init |

## 7c. Quote lifecycle and the compliance deadlock

```
                       ┌──────── cancel_quote ────────┐
                       │        (refunds bond)        │
                       ▼                              │
Created ──accept──> Accepted ──settle──> Settled      │
   │                    │                   │         │
   └──── expire_quote ──┴──> Expired        │         │
        (status only, moves nothing)        │         │
                    │                       │         │
                    ▼                       ▼         ▼
            ┌──────────────────────────────────────────────┐
            │  reclaim_escrow  — the funder withdraws       │
            │  (works at zero balance, closes the vault)    │
            └───────────────┬──────────────────────────────┘
                            │ blocked by the hook?
                            ▼
            ┌──────────────────────────────────────────────┐
            │  quarantine_escrow (admin) → derived PDA      │
            │  release_quarantine (beneficiary, hook-gated) │
            └───────────────┬──────────────────────────────┘
                            ▼
                      close_quote  (rent back to seller)
```

**Why expiry moves no tokens.** The obvious design — expire and refund together
— has a fatal property under a compliance hook: if either refund leg is vetoed,
the whole instruction fails and the quote can never leave a non-terminal state.
Liveness of the state machine would depend on the compliance policy, which is
backwards. Splitting them means expiry always succeeds.

**Why `close_quote` refuses while a vault is open.** Closing the quote destroys
the `Quote` PDA, and that PDA *is* the vaults' authority. Close it first and the
vaults become permanently unspendable — nothing could ever sign for them again.

**The deadlock and its resolution** are covered in `docs/ROADMAP.md` under the
lifecycle gate, and formalised as INV-19 and INV-20.

## 8. Confidential cash leg (Milestone 4)

A confidential transfer replaces "the amount is a number in the account" with
"the amount is an ElGamal ciphertext, and here are zero-knowledge proofs that
the arithmetic was done honestly".

The standard confidential transfer uses three proof contexts. Veil settlement
adds a fourth exact-payment binding context, and all four are verified by the ZK
ElGamal Proof program before the single settlement instruction consumes them:

| Proof | What it demonstrates |
|---|---|
| Ciphertext equality | The sender's new balance ciphertext is consistent with the old one minus the transferred amount. |
| Grouped ciphertext validity | The amount was encrypted correctly under the sender's, receiver's *and* auditor's keys — so the auditor can decrypt too. |
| Batched range | Every hidden value is within `[0, 2^64)`. This is what stops a "transfer of negative money" that would mint tokens out of thin air. |
| Ciphertext-ciphertext equality | The transfer's destination ciphertext represents exactly the amount committed inside the immutable signed quote. This is INV-22. |

Balances are split into **pending** and **available**. An incoming transfer
lands in pending; the owner calls `apply_pending_balance` to move it to
available. This exists so an attacker cannot grief you by flooding your account
with tiny transfers that invalidate the balance ciphertext you are mid-proof
about.

The resulting `settle_confidential` transaction has been measured by execution:
977 bytes, 21 accounts, seven writable accounts and 115,243–197,741 compute
units across compatible runs. Three valid-looking underpayment attacks are
rejected by name against the same quote that then settles correctly. The public
bond plus confidential cash split is the implemented design; dual-leg
confidentiality remains out of scope.

---

## 9. Repository layout

```
veil-dvp/
├── apps/web/              Next.js simulated settlement walkthrough
├── programs/
│   ├── veil-settlement/   quote lifecycle + atomic DvP + INV-22 binding
│   └── eligibility-hook/  Token-2022 transfer hook
├── tests/                 Rust test crate (veil-tests)
│   ├── src/lib.rs         LiteSVM fixtures
│   ├── src/bin/integrated.rs  the real-validator settlement harness
│   ├── unit/              pure logic and property tests
│   ├── integration/       happy paths
│   ├── adversarial/       attacks that must fail
│   └── confidential/      layout, binding, encoding parity, guards
├── tools/                 out-of-workspace crates (own lockfiles)
├── scripts/               verification, secret scan, M4 evidence runs
├── artifacts/             measured evidence, committed
└── docs/
```

**`packages/` is empty scaffolding.** The directories `client`, `shared` and
`test-utils` were created by the initial Anchor layout and never filled: nothing
is tracked in them and nothing imports them. The separate TypeScript client they
were meant to hold was never needed, because the integrated harness encodes
instructions from the programs' **own Rust types**, which is strictly better —
there is no second definition to drift out of sync with the deployed bytecode.

`tests/` is a real Cargo crate whose `Cargo.toml` declares explicit `[[test]]`
targets pointing into the four category directories. Cargo's default would put
everything in one flat folder; the explicit targets buy us the structure without
fighting the tool.
