# Veil DvP

**Atomic delivery-versus-payment for tokenized financial assets on Solana, with
enforced participant eligibility and a confidential cash leg.**

> A buyer receives a tokenized bond **if and only if** the seller receives
> payment.

---

> ### ⚠️ Read this first
>
> This is an **educational prototype on a test cluster**. It is **not audited**,
> **not a securities platform**, and **not compliant** with any regulatory
> regime. Every token here is a **mock asset minted for a demo**:
>
> - the "Treasury bill" is **not** a Treasury bill;
> - the "settlement dollar" is **not** a dollar and is **not USDC**;
> - "issuer", "eligibility administrator" and "auditor" are **demo roles**, not
>   legal authorities.
>
> Never deployed to mainnet. Never handles real money or real securities.

---

## The problem

If you sell me a bond and I pay you, one of us goes first — and whoever goes
first carries the risk that the other side takes the value and disappears. In
traditional finance this is solved by a central depository that holds both sides
and swaps them at the same instant. It works, and it requires trusting an
institution.

Solana makes that swap a property of the machine instead. A Solana **transaction
is atomic**: every instruction succeeds, or the runtime throws away every account
change it made. Put both transfers in one transaction and "both or neither" stops
being a promise.

Veil DvP adds the three things a real settlement system needs on top of that:

| Requirement | How |
|---|---|
| Only eligible parties may hold the security | Token-2022 **transfer hook** checking an onchain eligibility registry |
| Quotes cannot be altered, replayed or front-run | A **terms hash** binding parties, assets, amounts, expiry, nonce, program ID and cluster |
| The price paid is not public | Token-2022 **confidential transfers** on the cash leg |

---

## Status

| Milestone | Status |
|---|---|
| M0 Foundation | ✅ Complete — programs build, 17 tests |
| M1 Public DvP spine | ✅ Complete — atomic two-leg settlement |
| M2 Eligibility + lifecycle | ✅ Complete — Token-2022 transfer hook, full quote lifecycle, **86 tests** |
| M3 Quote integrity | ✅ Complete — Ed25519-signed offchain RFQ, **104 tests** |
| M4 Confidential · M5 Product · M6 Release | ⬜ |

Full detail in [`docs/ROADMAP.md`](docs/ROADMAP.md).

---

## Quick start

**Requirements:** macOS or Linux, ~8 GB free disk.

### 1. Install the toolchain

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
```

```bash
sh -c "$(curl -sSfL https://release.anza.xyz/v4.1.2/install)"
```

```bash
cargo install --git https://github.com/solana-foundation/anchor avm --tag v1.1.2 --force && avm install 1.1.2 && avm use 1.1.2
```

Add to your shell profile:

```bash
export PATH="$HOME/.avm/bin:$HOME/.cargo/bin:$HOME/.local/share/solana/install/active_release/bin:$PATH"
```

> **Note.** Installing Anchor switches the active Solana release to **3.1.10**.
> That is expected — Anchor 1.1.2 manages its own toolchain, and 3.1.10 is the
> version it is validated against. Keep 4.1.2 installed for running a local
> validator. Switch with `agave-install init <version>`.

### 2. Create a project-local deploy wallet

Never a mainnet key. `.keys/` is gitignored.

```bash
mkdir -p .keys && chmod 700 .keys && solana-keygen new --no-bip39-passphrase -o .keys/deployer.json
```

### 3. Build and test

```bash
anchor build
```

```bash
cargo test --workspace
```

Expected: two `.so` artifacts, two IDLs, **104 passing tests**.

### 4. Verify your versions

```bash
rustc --version && solana --version && anchor --version && node --version
```

Reference: rustc 1.97.1 host / 1.89.0 build · solana-cli 3.1.10 (build) ·
anchor-cli 1.1.2 · node v26.4.0.

---

## Repository layout

```
├── programs/
│   ├── veil-settlement/    quote lifecycle + atomic DvP
│   └── eligibility-hook/   Token-2022 transfer hook
├── tests/                  Rust test crate (LiteSVM)
│   ├── unit/ integration/ adversarial/ confidential/
├── packages/               TS client, shared encoding, test utils
├── apps/web/               Next.js frontend
├── scripts/                seed, demo, deployment verification
└── docs/
```

---

## Documentation

| Document | What it covers |
|---|---|
| [`docs/MASTER_SPEC.md`](docs/MASTER_SPEC.md) | Authoritative specification: assets, programs, quote integrity, pinned versions |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | System map, PDA map, settlement sequence, why escrow over delegates |
| [`docs/SECURITY_INVARIANTS.md`](docs/SECURITY_INVARIANTS.md) | The 18 invariants, their enforcing code and proving tests |
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | Milestones and risk register |
| [`docs/LIMITATIONS.md`](docs/LIMITATIONS.md) | What the system does **not** do |
| [`CLAUDE.md`](CLAUDE.md) | Working context, commands, version traps |

---

## Security invariants

Eighteen non-negotiable properties, each mapped to enforcing code and a proving
test. An invariant with no passing test is not considered implemented.

Find every enforcement site:

```bash
rg "INV-0" programs/
```

The six that shape most of the design:

- **INV-01 Atomicity** — the bond cannot move without payment, or payment without the bond.
- **INV-03 Exact terms** — executed trade must match the accepted quote exactly.
- **INV-06 Single execution** — a quote settles at most once.
- **INV-14 No hidden custody** — the program never holds more authority than the trade requires.
- **INV-16 Non-bypassability** — eligibility is enforced by the asset itself; calling Token-2022 directly still triggers it.
- **INV-18 Escrow does not launder eligibility** — and the administrator's quarantine path grants no claim on the assets.

---

## Licence

MIT. Provided as-is for educational purposes, with no warranty of any kind.
