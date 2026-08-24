# Viel DVP minimal devnet failure and recovery evidence

**Result:** 5 of 5 cases passed on 24 August 2026.  
**Program:** [`DDcbHcd32dQVXhtVDLQ4HgGeNWwcuJpUF7ZaXgoWyGmL`](https://explorer.solana.com/address/DDcbHcd32dQVXhtVDLQ4HgGeNWwcuJpUF7ZaXgoWyGmL?cluster=devnet)

This suite tested how the separate minimal public-devnet program behaves when a
trade should not complete, and whether deposited test assets can be recovered.
It used newly created mock tokens with no real-world value.

| Case | Verified result |
|---|---|
| Incomplete settlement | Rejected with `DepositsIncomplete` (6006); no deposit or settlement state changed |
| Wrong token | Rejected with `WrongMint` (6008); wrong token stayed with the seller and the vault stayed empty |
| Duplicate deposit | Rejected with `AlreadyDeposited` (6005); the vault held one unit and cancellation returned it |
| Cancellation | Seller asset restored from 19 to 20; buyer payment restored from 4,750 to 5,000; both vaults ended at zero |
| Expiry | Rejected with `TradeExpired` (6003); no asset moved and the vault stayed empty |

## Rejected transactions

- [Incomplete settlement](https://explorer.solana.com/tx/3EUhk16Mi8EU29EDvaZkRSDeJSLf5cNoieAysUb7jHi3SqyvoguvZDUxLtsRw1g1yCvjXr4u8DsRcXJFDx7hp4hn?cluster=devnet)
- [Wrong token](https://explorer.solana.com/tx/V7TKdjjMsnYsNu9msaHpp5fSBE657MCMDLnUJ2nD8LQyzayq26ke6vPeP2XKiLzFhex3q6nJ3AePAQ4NtU7Zpue?cluster=devnet)
- [Duplicate deposit](https://explorer.solana.com/tx/4w27Hgi3og3ya3U9M5G9JZsdVWXJAF6gdi4De984hHQaf6kMRf1SreiPvLqWt3KwYLdVTbZrnEXDA7kpsJWBrh8n?cluster=devnet)
- [Expired deposit](https://explorer.solana.com/tx/5Ya269AEup13H4j5jgD3ns52DnHa78z2yH2pnaCApRBTQf3pzCtfBAYau9NXkqtVhpuvHGptrQA4W9t9ze8h6NSA?cluster=devnet)

A failed Explorer status is the expected outcome for these four cases: it proves
the program refused the unsafe action, while the program log records the exact
reason.

## Recovery transaction

- [Fully funded trade cancelled and both parties refunded](https://explorer.solana.com/tx/DnFDbDZPPwchfXrYrCSrN8TVgFTN4QAxvDPtRYef1gn6Duyvq6gdQESXHBqdgXuBv79fBBMzXwfAbR2Hbbt947P?cluster=devnet)

Before cancellation, one asset token and 250 payment tokens were locked in
separate program-controlled vaults. Afterwards, both vault balances were zero
and both parties' starting balances were restored exactly.

## Claim boundary

Together with the [happy-path baseline](DEVNET_BASELINE_EVIDENCE.md), this proves
the minimal program's successful settlement and named failure/recovery paths on
public devnet. It does not make the prototype production-ready and does not
prove the repository's confidential Token-2022 architecture on a public cluster.
