/**
 * Demonstration fixtures.
 *
 * Imported **only** by `demo.ts`. It is a separate file for readability, not a
 * separate concern: the rule that demo data never reaches a screen believing it
 * is talking to a validator is enforced by the adapter registry, which is the
 * only thing that constructs `DemoAdapter`.
 *
 * Everything here is deterministic. No `Math.random`, no `Date.now`. The
 * numbers echo the real measured settlement in
 * `artifacts/m4-integrated-settlement.json` — 100 bonds against a protected
 * 95,000.00, reserved inside 120,000.00, leaving 25,000.00 — so the demo cannot
 * drift from what the protocol actually did.
 *
 * These are mock instruments. The identifiers are ISIN-*shaped* but are not
 * real security identifiers, and the issuers are invented.
 */

import type { Asset, Bond, Party, TokenAmount } from "@/lib/domain";

/** Fixed clock. A demo that moves with the wall clock is not reproducible. */
export const DEMO_NOW = 1_786_000_000;

export const DAY = 86_400;

export const CASH: Asset = {
  mint: "CashMockUSDxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
  symbol: "mUSD",
  name: "Mock Settlement Dollar",
  decimals: 6,
  participantChecks: false,
  supportsProtectedAmounts: true,
};

export const cash = (units: string): TokenAmount => ({
  base: BigInt(units),
  decimals: 6,
  symbol: CASH.symbol,
});

export const bondAmount = (n: number, symbol: string): TokenAmount => ({
  base: BigInt(n),
  decimals: 0,
  symbol,
});

/* ------------------------------------------------------------ the parties -- */

export const YOU: Party = {
  address: "YouNorthgateSecuritiesMockAddressxxxxxxxxxxx",
  name: "Northgate Securities",
};
export const RAVENSBOURNE: Party = {
  address: "BuYerInvestorMockAddressxxxxxxxxxxxxxxxxxxxx",
  name: "Ravensbourne Asset Management",
};
export const CALDER: Party = {
  address: "CalderPensionTrusteesMockAddressxxxxxxxxxxxx",
  name: "Calder Pension Trustees",
};
export const MERIDIAN: Party = {
  address: "MeridianLifeAssuranceMockAddressxxxxxxxxxxxx",
  name: "Meridian Life Assurance",
};
export const HALLAM: Party = {
  address: "HallamTreasuryPartnersMockAddressxxxxxxxxxxx",
  name: "Hallam Treasury Partners",
};

/* -------------------------------------------------------------- the bonds -- */

export const BONDS: readonly Bond[] = [
  {
    id: "b-gilt35",
    mint: "BondMockGiLt2035xxxxxxxxxxxxxxxxxxxxxxxxxxx",
    name: "Mock Treasury Note 2035",
    issuer: "HM Mock Treasury",
    identifier: "MK0009998888",
    instrumentType: "government",
    currency: "GBP",
    couponPercent: 4.25,
    maturity: "2035-06-07",
    decimals: 0,
    symbol: "GILT-35",
  },
  {
    id: "b-gilt29",
    mint: "BondMockGiLt2029xxxxxxxxxxxxxxxxxxxxxxxxxxx",
    name: "Mock Treasury Note 2029",
    issuer: "HM Mock Treasury",
    identifier: "MK0009991111",
    instrumentType: "government",
    currency: "GBP",
    couponPercent: 3.5,
    maturity: "2029-09-22",
    decimals: 0,
    symbol: "GILT-29",
  },
  {
    id: "b-eib31",
    mint: "BondMockEib2031xxxxxxxxxxxxxxxxxxxxxxxxxxxx",
    name: "Mock Development Bank 2031",
    issuer: "Mock Development Bank",
    identifier: "MK0004442222",
    instrumentType: "supranational",
    currency: "EUR",
    couponPercent: 2.875,
    maturity: "2031-03-15",
    decimals: 0,
    symbol: "MDB-31",
  },
  {
    id: "b-utility33",
    mint: "BondMockUtility33xxxxxxxxxxxxxxxxxxxxxxxxxx",
    name: "Northway Utilities 2033",
    issuer: "Northway Utilities plc",
    identifier: "MK0007773333",
    instrumentType: "corporate",
    currency: "GBP",
    couponPercent: 5.125,
    maturity: "2033-11-30",
    decimals: 0,
    symbol: "NWU-33",
  },
  {
    id: "b-covered28",
    mint: "BondMockCovered28xxxxxxxxxxxxxxxxxxxxxxxxxx",
    name: "Sandmere Covered 2028",
    issuer: "Sandmere Bank",
    identifier: "MK0002225555",
    instrumentType: "covered",
    currency: "EUR",
    couponPercent: 3.0,
    maturity: "2028-04-18",
    decimals: 0,
    symbol: "SMC-28",
  },
  {
    id: "b-city30",
    mint: "BondMockCity2030xxxxxxxxxxxxxxxxxxxxxxxxxxx",
    name: "City of Ashford 2030",
    issuer: "City of Ashford",
    identifier: "MK0006661111",
    instrumentType: "municipal",
    currency: "USD",
    couponPercent: 4.6,
    maturity: "2030-07-01",
    decimals: 0,
    symbol: "ASH-30",
  },
];

export function bondById(id: string): Bond | undefined {
  return BONDS.find((b) => b.id === id);
}

export function bondByMint(mint: string): Bond | undefined {
  return BONDS.find((b) => b.mint === mint);
}

/** The bond used by the settlement fixtures and the guided demo. */
export const PRIMARY_BOND = BONDS[0];

/** The programs, from `CLAUDE.md`. Real ids; no transaction is ever claimed. */
export const SETTLEMENT_PROGRAM = "Bc5EE7Ctgi6xL3y4xTUwaDCBWsBTHKCJmaJx3c2jj6Jd";
export const PARTICIPANT_PROGRAM = "Bn2RkCrgNpEQMavpvk8CwXw7NRX4wEgccUtQDJxAYHFV";
