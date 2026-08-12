/**
 * The deterministic demo adapter.
 *
 * Together with `demo-fixtures.ts` this is the **only** place in the
 * application permitted to construct example data. Nothing imports either file
 * except the adapter registry, so a demo value cannot reach a screen that
 * believes it is talking to a validator.
 *
 * Four rules it does not break:
 *
 *  1. **No invented transaction signatures.** A real settlement produces a
 *     base58 signature; a simulated one produces `undefined`, and the UI says
 *     so rather than showing a plausible-looking lie. There is not one fake
 *     signature in this file.
 *  2. **Deterministic.** No `Math.random`, no `Date.now`. The same click order
 *     always produces the same screen, which is what makes it safe to present.
 *  3. **The protected amount is never on the settlement object.** It lives in a
 *     private map and is only handed out by `revealPayment`, one settlement at
 *     a time, on an explicit user action.
 *  4. **Discovery is not on chain and never claims to be.** The settlement
 *     programs have no discovery model; listings and requests exist only here.
 */

import type {
  Bond,
  BuyRequest,
  DashboardSummary,
  MarketFilters,
  ParticipantCheck,
  PortfolioSummary,
  SearchResult,
  SellListing,
  Settlement,
  SettlementActivity,
  SettlementDraft,
  Stage,
  StageId,
  TokenAmount,
  UserAction,
} from "@/lib/domain";
import type { Asset } from "@/lib/domain";
import type {
  AdapterError,
  BuyRequestDraft,
  NetworkStatus,
  Result,
  SellListingDraft,
  VeilAdapter,
} from "@/lib/adapter/types";
import {
  BONDS,
  CALDER,
  CASH,
  DAY,
  DEMO_NOW,
  HALLAM,
  MERIDIAN,
  PARTICIPANT_PROGRAM,
  PRIMARY_BOND,
  RAVENSBOURNE,
  SETTLEMENT_PROGRAM,
  YOU,
  bondAmount,
  bondById,
  cash,
} from "@/lib/adapter/demo-fixtures";

/* ------------------------------------------------------------- authoring -- */

const STAGE_TEXT: Record<
  StageId,
  { title: string; note: string; where: Stage["where"]; visibility: Stage["visibility"] }
> = {
  created: {
    title: "Settlement created",
    note: "The seller set the terms and reserved the asset being sold.",
    where: "on-chain",
    visibility: "public",
  },
  confirmed: {
    title: "Other party confirmed",
    note: "The buyer agreed to the terms and passed their participant checks.",
    where: "on-chain",
    visibility: "public",
  },
  reserved: {
    title: "Funds reserved",
    note: "The buyer's payment was moved into a secure trade account and protected.",
    where: "on-chain",
    visibility: "protected",
  },
  verified: {
    title: "Privacy verified",
    note: "The program confirmed the correct amount would be paid, without publishing it.",
    where: "on-chain",
    visibility: "protected",
  },
  exchanged: {
    title: "Exchange completed",
    note: "The asset and the payment moved together in a single step.",
    where: "on-chain",
    visibility: "protected",
  },
  returned: {
    title: "Unused funds returned",
    note: "Everything reserved but not spent went back to the buyer.",
    where: "on-chain",
    visibility: "public",
  },
  closed: {
    title: "Trade closed",
    note: "The secure trade accounts were closed and their deposits refunded.",
    where: "on-chain",
    visibility: "public",
  },
};

const ORDER: StageId[] = [
  "created",
  "confirmed",
  "reserved",
  "verified",
  "exchanged",
  "returned",
  "closed",
];

function buildStages(reached: StageId | null): Stage[] {
  const reachedIndex = reached === null ? -1 : ORDER.indexOf(reached);
  return ORDER.map((id, index) => {
    const text = STAGE_TEXT[id];
    const state: Stage["state"] =
      index <= reachedIndex ? "done" : index === reachedIndex + 1 ? "active" : "pending";
    return {
      id,
      title: text.title,
      note: text.note,
      where: text.where,
      visibility: text.visibility,
      state,
      // Demo timestamps step backwards from the fixed clock. No signature:
      // nothing here happened on a chain.
      at: state === "done" ? DEMO_NOW - (reachedIndex - index + 1) * 900 : undefined,
    };
  });
}

const SECURITY_CHECKS = [
  {
    id: "atomic",
    claim: "Both sides exchanged together",
    passed: true,
    invariant: "INV-01",
  },
  {
    id: "exact",
    claim: "The exact agreed payment was verified",
    passed: true,
    invariant: "INV-22",
  },
  {
    id: "replay",
    claim: "The completed trade cannot be reused",
    passed: true,
    invariant: "INV-06",
  },
  {
    id: "eligible",
    claim: "Only approved participants received the asset",
    passed: true,
    invariant: "INV-05",
  },
  {
    id: "custody",
    claim: "No open-ended access to anyone's wallet",
    passed: true,
    invariant: "INV-14",
  },
  {
    id: "recovery",
    claim: "Unused funds were returned in full",
    passed: true,
    invariant: "INV-19",
  },
] as const;

const PRIVACY_VERIFICATIONS = [
  {
    id: "pv-1",
    purpose: "Confirms the payer really holds the balance they are spending",
    status: "closed" as const,
    technicalName: "CiphertextCommitmentEquality",
  },
  {
    id: "pv-2",
    purpose: "Confirms the protected amounts are well formed for every party",
    status: "closed" as const,
    technicalName: "BatchedGroupedCiphertext3HandlesValidity",
  },
  {
    id: "pv-3",
    purpose: "Confirms no value was created out of nothing",
    status: "closed" as const,
    technicalName: "BatchedRangeProofU128",
  },
  {
    id: "pv-4",
    purpose: "Confirms the payment equals the agreed price — the key check",
    status: "closed" as const,
    technicalName: "CiphertextCiphertextEquality",
  },
];

function advanced(reference: string) {
  return {
    settlementProgramId: SETTLEMENT_PROGRAM,
    participantProgramId: PARTICIPANT_PROGRAM,
    tradeFingerprint: `demo-fingerprint-${reference.toLowerCase()}`,
    accounts: {
      settlementRecord: "5LzE1qPBoabXB6FXhrzyJNg9WyVMAZhNKWnqKjziUqvz",
      secureAssetAccount: "Fje528R8Bs5ZH6EukM7Xg3dGhrkcJoVHit4DUYqgQmjL",
      securePaymentAccount: "5nxd1Hat8LR2zBBQtfmW778zRmyAR8tG4yfjeXpBEjnM",
    },
    privacyVerifications: PRIVACY_VERIFICATIONS,
    // Empty, and deliberately so: no demo action produced a transaction.
    transactions: [],
    securityChecks: SECURITY_CHECKS.map((c) => ({ ...c })),
  };
}

/* ------------------------------------------------------------- settlement -- */

interface DemoRecord {
  settlement: Settlement;
  /** Held apart from the settlement so it can never be serialised with it. */
  protectedPayment: TokenAmount;
}

function makeRecord(input: {
  id: string;
  reference: string;
  reached: StageId | null;
  state: Settlement["state"];
  bucket: Settlement["bucket"];
  bond: Bond;
  quantity: number;
  price: string;
  buyer?: typeof RAVENSBOURNE;
  reserved?: string;
  returned?: string;
  nextAction?: Settlement["nextAction"];
  expiresIn: number;
  createdOffset?: number;
}): DemoRecord {
  const bondAsset: Asset = {
    mint: input.bond.mint,
    symbol: input.bond.symbol,
    name: input.bond.name,
    decimals: 0,
    participantChecks: true,
    supportsProtectedAmounts: false,
  };
  const buyer = input.buyer ?? RAVENSBOURNE;
  return {
    protectedPayment: cash(input.price),
    settlement: {
      id: input.id,
      reference: input.reference,
      state: input.state,
      bucket: input.bucket,
      nextAction: input.nextAction,
      seller: YOU,
      buyer,
      assetSold: bondAsset,
      quantity: bondAmount(input.quantity, input.bond.symbol),
      paymentAsset: CASH,
      // The plaintext is NOT here. Only the fact that it is protected.
      payment: { kind: "protected" },
      amountReserved: input.reserved ? cash(input.reserved) : undefined,
      amountReturned: input.returned ? cash(input.returned) : undefined,
      createdAt: DEMO_NOW - (input.createdOffset ?? 7200),
      expiresAt: DEMO_NOW + input.expiresIn,
      participantChecks: [
        { party: YOU, status: "approved", jurisdiction: "GB" },
        { party: buyer, status: "approved", jurisdiction: "GB" },
      ],
      stages: buildStages(input.reached),
      advanced: advanced(input.reference),
      source: "demo",
    },
  };
}

function seedSettlements(): Map<string, DemoRecord> {
  const records: DemoRecord[] = [
    makeRecord({
      id: "s-2201",
      reference: "VEIL-2201",
      reached: "created",
      state: "waiting-for-other-party",
      bucket: "needs-action",
      bond: PRIMARY_BOND,
      quantity: 100,
      price: "95000000000",
      expiresIn: 3300,
      createdOffset: 1800,
      nextAction: {
        who: "you",
        label: "Confirm this settlement",
        description:
          "Review the terms and confirm. Your payment is reserved but not spent until the exchange happens.",
      },
    }),
    makeRecord({
      id: "s-2198",
      reference: "VEIL-2198",
      reached: "reserved",
      state: "ready-to-exchange",
      bucket: "needs-action",
      bond: BONDS[1],
      quantity: 250,
      price: "240000000000",
      buyer: CALDER,
      reserved: "300000000000",
      expiresIn: 5400,
      createdOffset: 10800,
      nextAction: {
        who: "you",
        label: "Complete the exchange",
        description:
          "Both sides are ready. Completing moves the bonds and the payment together.",
      },
    }),
    makeRecord({
      id: "s-2195",
      reference: "VEIL-2195",
      reached: "confirmed",
      state: "ready-to-reserve",
      bucket: "in-progress",
      bond: BONDS[3],
      quantity: 75,
      price: "71000000000",
      buyer: MERIDIAN,
      expiresIn: 42000,
      createdOffset: 21600,
      nextAction: {
        who: "other-party",
        label: "Waiting for the other party",
        description: "The buyer is reserving their funds. Nothing is required from you.",
      },
    }),
    makeRecord({
      id: "s-2190",
      reference: "VEIL-2190",
      reached: "exchanged",
      state: "completed",
      bucket: "needs-action",
      bond: BONDS[2],
      quantity: 40,
      price: "38000000000",
      buyer: HALLAM,
      reserved: "50000000000",
      expiresIn: -600,
      createdOffset: 90000,
      nextAction: {
        who: "you",
        label: "Return unused funds",
        description:
          "The exchange is done. 12,000.00 mUSD was reserved and not spent — return it to close the trade.",
      },
    }),
    makeRecord({
      id: "s-2187",
      reference: "VEIL-2187",
      reached: "closed",
      state: "closed",
      bucket: "completed",
      bond: PRIMARY_BOND,
      quantity: 100,
      price: "95000000000",
      reserved: "120000000000",
      returned: "25000000000",
      expiresIn: -3600,
      createdOffset: 172800,
    }),
    makeRecord({
      id: "s-2180",
      reference: "VEIL-2180",
      reached: "closed",
      state: "closed",
      bucket: "completed",
      bond: BONDS[4],
      quantity: 60,
      price: "57000000000",
      buyer: CALDER,
      reserved: "70000000000",
      returned: "13000000000",
      expiresIn: -90000,
      createdOffset: 604800,
    }),
  ];
  return new Map(records.map((r) => [r.settlement.id, r]));
}

/* --------------------------------------------------------------- market -- */

function seedListings(): SellListing[] {
  const mk = (
    id: string,
    bondIndex: number,
    seller: typeof YOU,
    available: number,
    minimum: number,
    expiresInDays: number,
    eligibility: SellListing["yourEligibility"],
    ready: boolean,
    isYours = false,
  ): SellListing => ({
    id,
    kind: "sell",
    bond: BONDS[bondIndex],
    seller,
    quantityAvailable: bondAmount(available, BONDS[bondIndex].symbol),
    minimumQuantity: bondAmount(minimum, BONDS[bondIndex].symbol),
    yourEligibility: eligibility,
    expiresAt: DEMO_NOW + expiresInDays * DAY,
    settlementReady: ready,
    paymentPreference: "protected",
    source: "demo",
    isYours,
  });

  return [
    mk("l-101", 0, YOU, 500, 50, 6, "approved", true, true),
    mk("l-102", 1, CALDER, 1_000, 100, 12, "approved", true),
    mk("l-103", 2, MERIDIAN, 350, 25, 2, "approved", true),
    mk("l-104", 3, HALLAM, 800, 100, 21, "not-approved", false),
    mk("l-105", 4, RAVENSBOURNE, 150, 25, 9, "approved", true),
    mk("l-106", 5, CALDER, 600, 50, 30, "expired", false),
  ];
}

function seedRequests(): BuyRequest[] {
  const mk = (
    id: string,
    bondIndex: number | undefined,
    wantedIssuer: string,
    instrumentType: BuyRequest["instrumentType"],
    currency: string,
    from: string,
    to: string,
    quantity: number,
    symbol: string,
    buyer: typeof YOU,
    expiresInDays: number,
    eligibility: BuyRequest["yourEligibility"],
    isYours = false,
  ): BuyRequest => ({
    id,
    kind: "buy",
    bond: bondIndex === undefined ? undefined : BONDS[bondIndex],
    wantedIssuer,
    instrumentType,
    currency,
    maturityFrom: from,
    maturityTo: to,
    quantityWanted: bondAmount(quantity, symbol),
    buyer,
    yourEligibility: eligibility,
    expiresAt: DEMO_NOW + expiresInDays * DAY,
    paymentPreference: "protected",
    source: "demo",
    isYours,
  });

  return [
    mk(
      "r-201",
      0,
      "HM Mock Treasury",
      "government",
      "GBP",
      "2034-01-01",
      "2036-12-31",
      250,
      "GILT-35",
      CALDER,
      10,
      "approved",
    ),
    mk(
      "r-202",
      undefined,
      "Any supranational",
      "supranational",
      "EUR",
      "2030-01-01",
      "2033-12-31",
      500,
      "MDB-31",
      MERIDIAN,
      5,
      "approved",
    ),
    mk(
      "r-203",
      3,
      "Northway Utilities plc",
      "corporate",
      "GBP",
      "2032-01-01",
      "2034-12-31",
      120,
      "NWU-33",
      YOU,
      14,
      "approved",
      true,
    ),
    mk(
      "r-204",
      undefined,
      "Any covered issuer",
      "covered",
      "EUR",
      "2027-01-01",
      "2029-12-31",
      300,
      "SMC-28",
      HALLAM,
      3,
      "not-approved",
    ),
  ];
}

/* --------------------------------------------------------------- adapter -- */

const NEXT_STAGE: Record<string, StageId> = {
  confirm: "confirmed",
  reserve: "reserved",
  verify: "verified",
  exchange: "exchanged",
  return: "returned",
  close: "closed",
};

const STATE_AFTER: Record<StageId, Settlement["state"]> = {
  created: "waiting-for-other-party",
  confirmed: "ready-to-reserve",
  reserved: "ready-to-exchange",
  verified: "ready-to-exchange",
  exchanged: "completed",
  returned: "funds-returned",
  closed: "closed",
};

const BUCKET_AFTER: Record<StageId, Settlement["bucket"]> = {
  created: "needs-action",
  confirmed: "in-progress",
  reserved: "in-progress",
  verified: "in-progress",
  exchanged: "in-progress",
  returned: "in-progress",
  closed: "completed",
};

function fail(
  code: AdapterError["code"],
  message: string,
  detail?: string,
): Result<never> {
  return { ok: false, error: { code, message, detail } };
}

function parseQuantity(input: string): number | undefined {
  const n = Number(input.trim().replace(/,/g, ""));
  return Number.isFinite(n) && n > 0 ? Math.floor(n) : undefined;
}

export class DemoAdapter implements VeilAdapter {
  readonly source = "demo" as const;

  private records = seedSettlements();
  private listings = seedListings();
  private requests = seedRequests();
  private extraActivity: SettlementActivity[] = [];
  private counter = 2202;
  private discoveryCounter = 300;

  /* --------------------------------------------------------- network -- */

  async network(): Promise<NetworkStatus> {
    return {
      label: "Simulated UI",
      kind: "demo",
      connected: true,
      note: "These screens use demonstration data and send no Solana transactions. Protocol proof is recorded separately.",
      paused: false,
    };
  }

  async now(): Promise<number> {
    return DEMO_NOW;
  }

  async listAssets(): Promise<readonly Asset[]> {
    const bondAssets: Asset[] = BONDS.map((b) => ({
      mint: b.mint,
      symbol: b.symbol,
      name: b.name,
      decimals: 0,
      participantChecks: true,
      supportsProtectedAmounts: false,
    }));
    return [...bondAssets, CASH];
  }

  async listBonds(): Promise<readonly Bond[]> {
    return BONDS;
  }

  /* ----------------------------------------------------- settlements -- */

  async listSettlements(): Promise<readonly Settlement[]> {
    return [...this.records.values()].map((r) => r.settlement);
  }

  async getSettlement(id: string): Promise<Settlement | undefined> {
    return this.records.get(id)?.settlement;
  }

  async checkParticipants(input: {
    readonly assetMint: string;
    readonly parties: readonly string[];
  }): Promise<readonly ParticipantCheck[]> {
    const known = [YOU, RAVENSBOURNE, CALDER, MERIDIAN, HALLAM];
    return input.parties.map((address) => {
      const match = known.find((p) => p.address === address);
      // A deterministic, visible failure case: any address ending in "0" is
      // treated as unapproved so the eligibility-failure state can be shown.
      const unapproved = !match && address.trim().endsWith("0");
      return {
        party: { address, name: match?.name },
        status: unapproved ? ("not-approved" as const) : ("approved" as const),
        jurisdiction: unapproved ? undefined : "GB",
      };
    });
  }

  async createSettlement(draft: SettlementDraft): Promise<Result<{ id: string }>> {
    if (draft.otherParty.trim().length < 32) {
      return fail("validation", "Enter a valid wallet address for the other party.");
    }
    const quantity = parseQuantity(draft.quantity);
    if (quantity === undefined) {
      return fail("validation", "Enter a quantity greater than zero.");
    }

    this.counter += 1;
    const id = `s-${this.counter}`;
    const bond = BONDS.find((b) => b.mint === draft.assetSoldMint) ?? PRIMARY_BOND;
    const record = makeRecord({
      id,
      reference: `VEIL-${this.counter}`,
      reached: "created",
      state: "waiting-for-other-party",
      bucket: "in-progress",
      bond,
      quantity,
      // The demo stores a fixed protected value rather than echoing the user's
      // typed price into a fixture that other screens read.
      price: "95000000000",
      expiresIn: Math.max(60, draft.expiresAt - DEMO_NOW),
      createdOffset: 0,
      nextAction: {
        who: "other-party",
        label: "Waiting for the other party",
        description: "They need to confirm before funds can be reserved.",
      },
    });
    this.records.set(id, record);
    this.extraActivity.unshift({
      id: `a-${id}`,
      kind: "settlement-created",
      title: `Settlement ${record.settlement.reference} created`,
      detail: `${quantity} ${bond.symbol} offered to the other party.`,
      at: DEMO_NOW,
      href: `/settlements/${id}`,
      source: "demo",
    });
    return { ok: true, value: { id } };
  }

  async revealPayment(id: string): Promise<Result<TokenAmount>> {
    const record = this.records.get(id);
    if (!record) return fail("validation", "That settlement could not be found.");
    return { ok: true, value: record.protectedPayment };
  }

  async advance(
    id: string,
    step: "confirm" | "reserve" | "verify" | "exchange" | "return" | "close",
  ): Promise<Result<Settlement>> {
    const record = this.records.get(id);
    if (!record) return fail("validation", "That settlement could not be found.");

    const stage = NEXT_STAGE[step];
    if (!stage) return fail("validation", "Unknown step.");

    const updated: Settlement = {
      ...record.settlement,
      state: STATE_AFTER[stage],
      bucket: BUCKET_AFTER[stage],
      stages: buildStages(stage),
      amountReserved:
        stage === "reserved" || record.settlement.amountReserved
          ? (record.settlement.amountReserved ?? cash("120000000000"))
          : undefined,
      amountReturned:
        stage === "returned" || stage === "closed"
          ? (record.settlement.amountReturned ?? cash("25000000000"))
          : record.settlement.amountReturned,
      nextAction:
        stage === "closed"
          ? {
              who: "nobody",
              label: "Complete",
              description: "Nothing further is required.",
            }
          : stage === "exchanged"
            ? {
                who: "you",
                label: "Return unused funds",
                description:
                  "The exchange is done. Return whatever was reserved and not spent.",
              }
            : record.settlement.nextAction,
    };
    this.records.set(id, { ...record, settlement: updated });
    return { ok: true, value: updated };
  }

  async attemptUnderpayment(id: string): Promise<Result<never>> {
    const record = this.records.get(id);
    if (!record) return fail("validation", "That settlement could not be found.");
    return fail(
      "rejected-by-protocol",
      "Payment rejected: the protected amount did not match the agreed price. No assets moved.",
      "The program compares the payment against the amount fixed when the settlement was created. " +
        "In the recorded run this is rejected by name as AmountBindingCommitmentMismatch, with every balance unchanged.",
    );
  }

  /* ------------------------------------------------------- discovery -- */

  async listSellListings(
    filters?: Partial<MarketFilters>,
  ): Promise<readonly SellListing[]> {
    return applySellFilters(this.listings, filters);
  }

  async listBuyRequests(
    filters?: Partial<MarketFilters>,
  ): Promise<readonly BuyRequest[]> {
    return applyBuyFilters(this.requests, filters);
  }

  async getSellListing(id: string): Promise<SellListing | undefined> {
    return this.listings.find((l) => l.id === id);
  }

  async getBuyRequest(id: string): Promise<BuyRequest | undefined> {
    return this.requests.find((r) => r.id === id);
  }

  async createSellListing(draft: SellListingDraft): Promise<Result<{ id: string }>> {
    const bond = bondById(draft.bondId);
    if (!bond) return fail("validation", "Choose a bond to offer.");
    const quantity = parseQuantity(draft.quantity);
    if (quantity === undefined)
      return fail("validation", "Enter a quantity greater than zero.");
    const minimum = parseQuantity(draft.minimumQuantity) ?? 1;
    if (minimum > quantity) {
      return fail(
        "validation",
        "The minimum parcel cannot exceed the quantity available.",
      );
    }
    const days = Number(draft.expiryDays);
    if (!Number.isFinite(days) || days < 1 || days > 90) {
      return fail("validation", "Choose between 1 and 90 days.");
    }

    this.discoveryCounter += 1;
    const id = `l-${this.discoveryCounter}`;
    this.listings = [
      {
        id,
        kind: "sell",
        bond,
        seller: YOU,
        quantityAvailable: bondAmount(quantity, bond.symbol),
        minimumQuantity: bondAmount(minimum, bond.symbol),
        yourEligibility: "approved",
        expiresAt: DEMO_NOW + days * DAY,
        settlementReady: true,
        paymentPreference: draft.paymentPreference,
        source: "demo",
        isYours: true,
      },
      ...this.listings,
    ];
    this.extraActivity.unshift({
      id: `a-${id}`,
      kind: "listing-created",
      title: `Listed ${quantity} ${bond.symbol} for sale`,
      detail: `${bond.name}. Discovery record only — nothing was submitted to a blockchain.`,
      at: DEMO_NOW,
      href: `/market/sell/${id}`,
      source: "demo",
    });
    return { ok: true, value: { id } };
  }

  async createBuyRequest(draft: BuyRequestDraft): Promise<Result<{ id: string }>> {
    if (draft.wantedIssuer.trim().length < 2) {
      return fail("validation", "Name the issuer or the kind of bond you want.");
    }
    const quantity = parseQuantity(draft.quantity);
    if (quantity === undefined)
      return fail("validation", "Enter a quantity greater than zero.");
    if (draft.maturityFrom && draft.maturityTo && draft.maturityFrom > draft.maturityTo) {
      return fail("validation", "The maturity range starts after it ends.");
    }
    const days = Number(draft.expiryDays);
    if (!Number.isFinite(days) || days < 1 || days > 90) {
      return fail("validation", "Choose between 1 and 90 days.");
    }

    this.discoveryCounter += 1;
    const id = `r-${this.discoveryCounter}`;
    const match = BONDS.find(
      (b) => b.issuer.toLowerCase() === draft.wantedIssuer.trim().toLowerCase(),
    );
    this.requests = [
      {
        id,
        kind: "buy",
        bond: match,
        wantedIssuer: draft.wantedIssuer.trim(),
        instrumentType: draft.instrumentType,
        currency: draft.currency,
        maturityFrom: draft.maturityFrom,
        maturityTo: draft.maturityTo,
        quantityWanted: bondAmount(quantity, match?.symbol ?? "units"),
        buyer: YOU,
        yourEligibility: "approved",
        expiresAt: DEMO_NOW + days * DAY,
        paymentPreference: draft.paymentPreference,
        source: "demo",
        isYours: true,
      },
      ...this.requests,
    ];
    this.extraActivity.unshift({
      id: `a-${id}`,
      kind: "request-created",
      title: `Requested ${quantity} ${match?.symbol ?? "units"} to buy`,
      detail: `${draft.wantedIssuer.trim()}. Discovery record only — nothing was submitted to a blockchain.`,
      at: DEMO_NOW,
      href: `/market/buy/${id}`,
      source: "demo",
    });
    return { ok: true, value: { id } };
  }

  async requestTerms(
    listingId: string,
    quantity: string,
  ): Promise<Result<{ id: string }>> {
    const listing = this.listings.find((l) => l.id === listingId);
    if (!listing) return fail("validation", "That listing could not be found.");
    if (listing.yourEligibility !== "approved") {
      return fail(
        "rejected-by-protocol",
        "You are not approved to hold this asset, so terms cannot be requested.",
      );
    }
    const wanted = parseQuantity(quantity);
    if (wanted === undefined)
      return fail("validation", "Enter a quantity greater than zero.");
    if (BigInt(wanted) < listing.minimumQuantity.base) {
      return fail(
        "validation",
        `The seller's minimum parcel is ${listing.minimumQuantity.base.toString()} ${listing.bond.symbol}.`,
      );
    }
    if (BigInt(wanted) > listing.quantityAvailable.base) {
      return fail("validation", "That is more than the seller has available.");
    }

    this.extraActivity.unshift({
      id: `a-terms-${listingId}-${wanted}`,
      kind: "terms-requested",
      title: `Requested terms for ${wanted} ${listing.bond.symbol}`,
      detail: `Sent to ${listing.seller.name ?? "the seller"}. Payment terms are agreed privately.`,
      at: DEMO_NOW,
      href: `/market/sell/${listingId}`,
      source: "demo",
    });
    return { ok: true, value: { id: listingId } };
  }

  async respondToRequest(
    requestId: string,
    quantity: string,
  ): Promise<Result<{ id: string }>> {
    const request = this.requests.find((r) => r.id === requestId);
    if (!request) return fail("validation", "That request could not be found.");
    const offered = parseQuantity(quantity);
    if (offered === undefined)
      return fail("validation", "Enter a quantity greater than zero.");

    this.extraActivity.unshift({
      id: `a-offer-${requestId}-${offered}`,
      kind: "terms-requested",
      title: `Offered ${offered} ${request.quantityWanted.symbol}`,
      detail: `Sent to ${request.buyer.name ?? "the buyer"}. Payment terms are agreed privately.`,
      at: DEMO_NOW,
      href: `/market/buy/${requestId}`,
      source: "demo",
    });
    return { ok: true, value: { id: requestId } };
  }

  /* --------------------------------------------- dashboard and search -- */

  async search(query: string): Promise<readonly SearchResult[]> {
    const q = query.trim().toLowerCase();
    if (q.length < 2) return [];
    const results: SearchResult[] = [];
    const hit = (haystack: string) => haystack.toLowerCase().includes(q);

    for (const bond of BONDS) {
      if (
        hit(bond.name) ||
        hit(bond.issuer) ||
        hit(bond.identifier) ||
        hit(bond.symbol)
      ) {
        results.push({
          id: `bond-${bond.id}`,
          kind: "bond",
          title: bond.name,
          subtitle: `${bond.issuer} · ${bond.identifier} · ${bond.currency}`,
          href: `/market?q=${encodeURIComponent(bond.identifier)}`,
          source: "demo",
        });
      }
    }
    for (const listing of this.listings) {
      if (
        hit(listing.bond.name) ||
        hit(listing.bond.issuer) ||
        hit(listing.seller.name ?? "")
      ) {
        results.push({
          id: `sell-${listing.id}`,
          kind: "sell",
          title: `${listing.bond.name} for sale`,
          subtitle: `${listing.seller.name ?? "Seller"} · ${listing.quantityAvailable.base.toString()} available`,
          href: `/market/sell/${listing.id}`,
          source: "demo",
        });
      }
    }
    for (const request of this.requests) {
      if (
        hit(request.wantedIssuer) ||
        hit(request.buyer.name ?? "") ||
        hit(request.bond?.name ?? "")
      ) {
        results.push({
          id: `buy-${request.id}`,
          kind: "buy",
          title: `Wanted: ${request.wantedIssuer}`,
          subtitle: `${request.buyer.name ?? "Buyer"} · ${request.quantityWanted.base.toString()} wanted`,
          href: `/market/buy/${request.id}`,
          source: "demo",
        });
      }
    }
    for (const { settlement } of this.records.values()) {
      // Deliberately no payment amount in the subtitle: search results are a
      // surface the protected value must never reach.
      if (
        hit(settlement.reference) ||
        hit(settlement.id) ||
        hit(settlement.buyer.name ?? "") ||
        hit(settlement.assetSold.name)
      ) {
        results.push({
          id: `settlement-${settlement.id}`,
          kind: "settlement",
          title: `${settlement.reference} · ${settlement.assetSold.name}`,
          subtitle: `${settlement.quantity.base.toString()} ${settlement.quantity.symbol} · ${settlement.buyer.name ?? "buyer"}`,
          href: `/settlements/${settlement.id}`,
          source: "demo",
        });
      }
    }
    for (const page of PAGES) {
      if (hit(page.title)) results.push(page);
    }
    return results.slice(0, 12);
  }

  async portfolio(): Promise<PortfolioSummary> {
    const reservedByBond = new Map<string, number>();
    const pendingByBond = new Map<string, number>();
    for (const { settlement } of this.records.values()) {
      if (settlement.bucket === "completed") continue;
      const key = settlement.assetSold.symbol;
      const qty = Number(settlement.quantity.base);
      if (settlement.seller.address === YOU.address) {
        reservedByBond.set(key, (reservedByBond.get(key) ?? 0) + qty);
      } else {
        pendingByBond.set(key, (pendingByBond.get(key) ?? 0) + qty);
      }
    }

    const held: [number, number][] = [
      [0, 640],
      [1, 1_250],
      [3, 180],
    ];

    return {
      holdings: held.map(([index, available]) => {
        const bond = BONDS[index];
        return {
          bond,
          available: bondAmount(available, bond.symbol),
          reserved: bondAmount(reservedByBond.get(bond.symbol) ?? 0, bond.symbol),
          pendingReceipt: bondAmount(pendingByBond.get(bond.symbol) ?? 0, bond.symbol),
          yourEligibility: "approved" as const,
        };
      }),
      cash: [
        {
          asset: CASH,
          available: cash("412500000000"),
          reserved: cash("350000000000"),
          protected: { kind: "protected" },
        },
      ],
      source: "demo",
    };
  }

  async activity(limit = 12): Promise<readonly SettlementActivity[]> {
    const base: SettlementActivity[] = [
      {
        id: "act-1",
        kind: "exchange-completed",
        title: "Exchange completed · VEIL-2190",
        detail: "40 MDB-31 delivered to Hallam Treasury Partners.",
        at: DEMO_NOW - 900,
        href: "/settlements/s-2190",
        source: "demo",
      },
      {
        id: "act-2",
        kind: "payment-verified",
        title: "Payment verified · VEIL-2190",
        detail: "The protected amount matched the agreed price.",
        at: DEMO_NOW - 1500,
        href: "/settlements/s-2190",
        source: "demo",
      },
      {
        id: "act-3",
        kind: "funds-reserved",
        title: "Funds reserved · VEIL-2198",
        detail: "Calder Pension Trustees reserved their payment privately.",
        at: DEMO_NOW - 5400,
        href: "/settlements/s-2198",
        source: "demo",
      },
      {
        id: "act-4",
        kind: "buyer-confirmed",
        title: "Buyer confirmed · VEIL-2195",
        detail: "Meridian Life Assurance agreed the terms.",
        at: DEMO_NOW - 14400,
        href: "/settlements/s-2195",
        source: "demo",
      },
      {
        id: "act-5",
        kind: "settlement-created",
        title: "Settlement created · VEIL-2201",
        detail: "100 GILT-35 offered to Ravensbourne Asset Management.",
        at: DEMO_NOW - 21600,
        href: "/settlements/s-2201",
        source: "demo",
      },
      {
        id: "act-6",
        kind: "funds-returned",
        title: "Unused funds returned · VEIL-2187",
        detail: "25,000.00 mUSD returned to the buyer and the trade closed.",
        at: DEMO_NOW - 90000,
        href: "/settlements/s-2187/receipt",
        source: "demo",
      },
    ];
    return [...this.extraActivity, ...base].slice(0, limit);
  }

  async actionsNeedingYou(): Promise<readonly UserAction[]> {
    const actions: UserAction[] = [];
    for (const { settlement } of this.records.values()) {
      if (settlement.nextAction?.who !== "you") continue;
      const secondsLeft = settlement.expiresAt - DEMO_NOW;
      actions.push({
        id: `ua-${settlement.id}`,
        title: `${settlement.nextAction.label} · ${settlement.reference}`,
        description: settlement.nextAction.description,
        actionLabel: settlement.nextAction.label,
        href: `/settlements/${settlement.id}`,
        urgency: secondsLeft < 0 ? "urgent" : secondsLeft < 7200 ? "soon" : "normal",
        source: "demo",
      });
    }

    // An opportunity about to lapse is also something needing attention.
    for (const listing of this.listings) {
      const daysLeft = (listing.expiresAt - DEMO_NOW) / DAY;
      if (listing.isYours && daysLeft < 7) {
        actions.push({
          id: `ua-${listing.id}`,
          title: `Your listing expires soon · ${listing.bond.symbol}`,
          description: `${listing.bond.name} stops being discoverable in under a week. Relist it if you still want to sell.`,
          actionLabel: "Review listing",
          href: `/market/sell/${listing.id}`,
          urgency: "soon",
          source: "demo",
        });
      }
    }

    // A failed participant check, which blocks a trade until it is resolved.
    const blocked = this.listings.find((l) => l.yourEligibility === "not-approved");
    if (blocked) {
      actions.push({
        id: `ua-eligibility`,
        title: "A participant check has not passed",
        description: `You are not approved to hold ${blocked.bond.name}. Your administrator must approve you before you can trade it.`,
        actionLabel: "See the opportunity",
        href: `/market/sell/${blocked.id}`,
        urgency: "normal",
        source: "demo",
      });
    }

    const rank = { urgent: 0, soon: 1, normal: 2 };
    return actions.sort((a, b) => rank[a.urgency] - rank[b.urgency]);
  }

  async dashboardSummary(): Promise<DashboardSummary> {
    const settlements = [...this.records.values()].map((r) => r.settlement);
    const portfolio = await this.portfolio();
    return {
      activeSettlements: settlements.filter((s) => s.bucket !== "completed").length,
      awaitingYou: settlements.filter((s) => s.nextAction?.who === "you").length,
      completedThisMonth: settlements.filter(
        (s) => s.bucket === "completed" && DEMO_NOW - s.createdAt < 30 * DAY,
      ).length,
      bondsHeld: portfolio.holdings.length,
    };
  }
}

/* ---------------------------------------------------------------- pages -- */

const PAGES: SearchResult[] = [
  {
    id: "page-market",
    kind: "page",
    title: "Market",
    subtitle: "Bonds for sale and requests to buy",
    href: "/market",
  },
  {
    id: "page-settlements",
    kind: "page",
    title: "Settlements",
    subtitle: "Everything in progress and completed",
    href: "/settlements",
  },
  {
    id: "page-assets",
    kind: "page",
    title: "Demo holdings",
    subtitle: "Simulated balances used by settlement walkthroughs",
    href: "/assets",
  },
  {
    id: "page-how",
    kind: "page",
    title: "How it works",
    subtitle: "The six protections, in plain language",
    href: "/how-it-works",
  },
];

/* --------------------------------------------------------------- filters -- */
/*
 * Exported so the market page and its tests share one implementation. Pure
 * functions over arrays: no adapter state, nothing to mock.
 */

export function applySellFilters(
  listings: readonly SellListing[],
  filters?: Partial<MarketFilters>,
): SellListing[] {
  if (!filters) return [...listings];
  const q = (filters.query ?? "").trim().toLowerCase();
  return listings.filter((l) => {
    if (
      q &&
      !(
        l.bond.name.toLowerCase().includes(q) ||
        l.bond.issuer.toLowerCase().includes(q) ||
        l.bond.identifier.toLowerCase().includes(q) ||
        l.bond.symbol.toLowerCase().includes(q) ||
        (l.seller.name ?? "").toLowerCase().includes(q)
      )
    ) {
      return false;
    }
    if (
      filters.currency &&
      filters.currency !== "any" &&
      l.bond.currency !== filters.currency
    ) {
      return false;
    }
    if (
      filters.instrumentType &&
      filters.instrumentType !== "any" &&
      l.bond.instrumentType !== filters.instrumentType
    ) {
      return false;
    }
    if (filters.issuer && filters.issuer !== "any" && l.bond.issuer !== filters.issuer)
      return false;
    if (filters.maturityFrom && l.bond.maturity < filters.maturityFrom) return false;
    if (filters.maturityTo && l.bond.maturity > filters.maturityTo) return false;
    if (filters.couponMin && l.bond.couponPercent < Number(filters.couponMin))
      return false;
    if (filters.couponMax && l.bond.couponPercent > Number(filters.couponMax))
      return false;
    if (
      filters.quantityMin &&
      l.quantityAvailable.base < BigInt(Math.floor(Number(filters.quantityMin) || 0))
    ) {
      return false;
    }
    if (filters.eligibleOnly && l.yourEligibility !== "approved") return false;
    if (filters.expiringSoon && l.expiresAt - DEMO_NOW > 7 * DAY) return false;
    return true;
  });
}

export function applyBuyFilters(
  requests: readonly BuyRequest[],
  filters?: Partial<MarketFilters>,
): BuyRequest[] {
  if (!filters) return [...requests];
  const q = (filters.query ?? "").trim().toLowerCase();
  return requests.filter((r) => {
    if (
      q &&
      !(
        r.wantedIssuer.toLowerCase().includes(q) ||
        (r.bond?.name ?? "").toLowerCase().includes(q) ||
        (r.bond?.identifier ?? "").toLowerCase().includes(q) ||
        (r.buyer.name ?? "").toLowerCase().includes(q)
      )
    ) {
      return false;
    }
    if (
      filters.currency &&
      filters.currency !== "any" &&
      r.currency !== filters.currency
    ) {
      return false;
    }
    if (
      filters.instrumentType &&
      filters.instrumentType !== "any" &&
      r.instrumentType !== filters.instrumentType
    ) {
      return false;
    }
    if (filters.issuer && filters.issuer !== "any" && r.wantedIssuer !== filters.issuer)
      return false;
    if (filters.maturityFrom && r.maturityTo < filters.maturityFrom) return false;
    if (filters.maturityTo && r.maturityFrom > filters.maturityTo) return false;
    if (
      filters.quantityMin &&
      r.quantityWanted.base < BigInt(Math.floor(Number(filters.quantityMin) || 0))
    ) {
      return false;
    }
    if (filters.eligibleOnly && r.yourEligibility !== "approved") return false;
    if (filters.expiringSoon && r.expiresAt - DEMO_NOW > 7 * DAY) return false;
    return true;
  });
}
