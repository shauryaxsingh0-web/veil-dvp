# Viel DVP minimal public-devnet baseline

## What this evidence is

On 22 August 2026, a separate minimal Anchor DvP program was deployed to Solana
devnet and used to complete a two-wallet exchange of two mock SPL tokens.

This is public-cluster evidence for the basic DvP lifecycle:

1. create a trade;
2. deposit the asset;
3. deposit the payment; and
4. release both legs through atomic settlement.

It is **not** a public deployment of this repository's advanced
`veil-settlement` or `eligibility-hook` programs. The baseline uses the standard
SPL Token interface and does not claim Token-2022 eligibility hooks,
confidential payment, signed RFQs, INV-22 enforcement, legal compliance,
production readiness or an independent audit.

No real money, bond, security or PDF was transferred. Every asset was a mock
devnet token created for the test.

## Public identifiers

- Minimal program: `DDcbHcd32dQVXhtVDLQ4HgGeNWwcuJpUF7ZaXgoWyGmL`
- Seller: `4PvJxpSHbBegnHWjjcewFu9hD8gJXezDuHAdsEy3niat`
- Buyer: `CWU1FNk9fXswzjFhHqPs7XWGS5YLPNEJigkrNyR1pqCG`
- Asset mint: `2fDaBAhfjvek2frZvDypi7zr9f2FueLDykNP6758PAyt`
- Payment mint: `7yAqgZZDxYeExBeY56GVLcutxqub5QwXannbdwSEjfKr`
- Trade account: `2LABAzN1eWW78nRkGEcfU18PNJh8y4wtGCksgRdfvt5y`

## Reconciled result

| Account | Before | After | Result |
|---|---:|---:|---|
| Seller asset | 1 | 0 | Passed |
| Buyer asset | 0 | 1 | Passed |
| Seller payment | 0 | 250 | Passed |
| Buyer payment | 1,000 | 750 | Passed |
| Asset vault | - | 0 | Passed |
| Payment vault | - | 0 | Passed |

The final trade state recorded both deposits, `settled = true` and
`cancelled = false`. Both vaults were empty after settlement.

## Finalised transaction trail

1. [Create trade](https://explorer.solana.com/tx/4ady2krbsp7fKm6Myt938X6EPfAfMa1pNS2VfHdyPLPZNJ2oQJGTUUz4xK5AP1TmiHDTRDSHs9TiRQbyqB1BJnXX?cluster=devnet)
2. [Deposit asset](https://explorer.solana.com/tx/2XwrJicmmeH7UwsEvhUJDgsEdY2GrLVCaH5eei9FZCNrfgnBcLFn9x2oRqNZX3RREBbq7tg8h8XcFKSGRb5QLMpc?cluster=devnet)
3. [Deposit payment](https://explorer.solana.com/tx/5VVCcfxwv5mUzwq8J6ZuUu7EeBas8AdaVnDPSap2iBchhM1t2eQmZkAZkcjV6fpR2CWBJ5zjJ5pWD32UUUyy1t5y?cluster=devnet)
4. [Settle atomically](https://explorer.solana.com/tx/2NhhkStR2W6vnGmxoA3h2i7Y8xDWYserNSGHQXHfNRLhruiD7bBW9Pef2cNSTK9yfiKjndztNCkX5AtuKyM44GN5?cluster=devnet)

All four signatures were independently checked with the Solana CLI and
reported `Finalized`.

## Claim boundary

The correct conclusion is narrow: a minimal Viel DVP program completed one
public-devnet happy-path trade with exactly reconciled balances. The repository's
advanced confidential and eligibility-aware architecture remains separately
evidenced by its local-validator tests and artifacts until those programs are
deployed and reproduced on a public cluster.

The corresponding rejected-action and refund evidence is recorded in
[`DEVNET_FAILURE_RECOVERY_EVIDENCE.md`](DEVNET_FAILURE_RECOVERY_EVIDENCE.md).
