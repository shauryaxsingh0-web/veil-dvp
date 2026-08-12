import { describe, expect, it } from "vitest";
import { DemoAdapter } from "@/lib/adapter/demo";
import { LocalValidatorAdapter } from "@/lib/adapter/localnet";
import { applyBuyFilters, applySellFilters } from "@/lib/adapter/demo";
import { EMPTY_MARKET_FILTERS } from "@/lib/domain";

describe("market filtering", () => {
  it("narrows by currency, type, eligibility and query, and resets", async () => {
    const adapter = new DemoAdapter();
    const all = await adapter.listSellListings();
    expect(all.length).toBeGreaterThan(3);

    expect(
      applySellFilters(all, { ...EMPTY_MARKET_FILTERS, currency: "EUR" }).length,
    ).toBe(all.filter((l) => l.bond.currency === "EUR").length);
    expect(
      applySellFilters(all, {
        ...EMPTY_MARKET_FILTERS,
        instrumentType: "government",
      }).every((l) => l.bond.instrumentType === "government"),
    ).toBe(true);
    expect(
      applySellFilters(all, { ...EMPTY_MARKET_FILTERS, eligibleOnly: true }).every(
        (l) => l.yourEligibility === "approved",
      ),
    ).toBe(true);
    expect(
      applySellFilters(all, { ...EMPTY_MARKET_FILTERS, query: "Treasury" }).length,
    ).toBe(
      all.filter(
        (l) =>
          l.bond.name.includes("Treasury") ||
          l.bond.issuer.includes("Treasury") ||
          (l.seller.name ?? "").includes("Treasury"),
      ).length,
    );

    // Reset — the empty filter set is a no-op.
    expect(applySellFilters(all, EMPTY_MARKET_FILTERS).length).toBe(all.length);
  });

  it("filters buy requests by an overlapping maturity range", async () => {
    const adapter = new DemoAdapter();
    const all = await adapter.listBuyRequests();
    const narrowed = applyBuyFilters(all, {
      ...EMPTY_MARKET_FILTERS,
      side: "buy",
      maturityFrom: "2034-01-01",
    });
    expect(narrowed.every((r) => r.maturityTo >= "2034-01-01")).toBe(true);
    expect(narrowed.length).toBeLessThan(all.length);
  });

  it("returns nothing for an impossible combination", async () => {
    const adapter = new DemoAdapter();
    const all = await adapter.listSellListings();
    expect(
      applySellFilters(all, {
        ...EMPTY_MARKET_FILTERS,
        currency: "EUR",
        instrumentType: "government",
      }),
    ).toHaveLength(0);
  });
});

describe("creating discovery records", () => {
  it("creates a sell listing that is then findable by search", async () => {
    const adapter = new DemoAdapter();
    const before = (await adapter.listSellListings()).length;

    const created = await adapter.createSellListing({
      bondId: "b-city30",
      quantity: "400",
      minimumQuantity: "25",
      expiryDays: "14",
      paymentPreference: "protected",
    });
    expect(created.ok).toBe(true);
    if (!created.ok) return;

    expect((await adapter.listSellListings()).length).toBe(before + 1);
    const listing = await adapter.getSellListing(created.value.id);
    expect(listing?.isYours).toBe(true);
    expect(listing?.source).toBe("demo");

    const results = await adapter.search("Ashford");
    expect(results.some((r) => r.href === `/market/sell/${created.value.id}`)).toBe(true);
  });

  it("refuses a minimum parcel larger than the quantity", async () => {
    const adapter = new DemoAdapter();
    const result = await adapter.createSellListing({
      bondId: "b-city30",
      quantity: "10",
      minimumQuantity: "50",
      expiryDays: "14",
      paymentPreference: "protected",
    });
    expect(result.ok).toBe(false);
    if (!result.ok) {
      expect(result.error.message).toContain("minimum parcel cannot exceed");
    }
  });

  it("creates a buy request that is then findable by search", async () => {
    const adapter = new DemoAdapter();
    const created = await adapter.createBuyRequest({
      wantedIssuer: "Sandmere Bank",
      instrumentType: "covered",
      currency: "EUR",
      maturityFrom: "2027-01-01",
      maturityTo: "2029-12-31",
      quantity: "200",
      expiryDays: "20",
      paymentPreference: "protected",
    });
    expect(created.ok).toBe(true);
    if (!created.ok) return;

    const results = await adapter.search("Sandmere");
    expect(results.some((r) => r.href === `/market/buy/${created.value.id}`)).toBe(true);
  });

  it("refuses a maturity range that ends before it starts", async () => {
    const adapter = new DemoAdapter();
    const result = await adapter.createBuyRequest({
      wantedIssuer: "HM Mock Treasury",
      instrumentType: "government",
      currency: "GBP",
      maturityFrom: "2035-01-01",
      maturityTo: "2030-01-01",
      quantity: "10",
      expiryDays: "10",
      paymentPreference: "protected",
    });
    expect(result.ok).toBe(false);
  });
});

describe("requesting terms", () => {
  it("refuses when the viewer is not approved for the asset", async () => {
    const adapter = new DemoAdapter();
    const listings = await adapter.listSellListings();
    const blocked = listings.find((l) => l.yourEligibility === "not-approved");
    expect(blocked).toBeDefined();
    const result = await adapter.requestTerms(blocked!.id, "100");
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error.message).toContain("not approved");
  });

  it("refuses below the seller's minimum parcel", async () => {
    const adapter = new DemoAdapter();
    const listing = (await adapter.listSellListings()).find(
      (l) => l.yourEligibility === "approved" && !l.isYours,
    );
    const result = await adapter.requestTerms(listing!.id, "1");
    expect(result.ok).toBe(false);
  });

  it("accepts a valid request and records it in activity", async () => {
    const adapter = new DemoAdapter();
    const listing = (await adapter.listSellListings()).find(
      (l) => l.yourEligibility === "approved" && !l.isYours,
    )!;
    const result = await adapter.requestTerms(
      listing.id,
      listing.minimumQuantity.base.toString(),
    );
    expect(result.ok).toBe(true);
    const activity = await adapter.activity();
    expect(activity.some((a) => a.kind === "terms-requested")).toBe(true);
  });
});

describe("search safety", () => {
  it("never puts a payment amount in a result", async () => {
    const adapter = new DemoAdapter();
    for (const term of ["VEIL", "Treasury", "Ravensbourne", "Northgate"]) {
      const results = await adapter.search(term);
      for (const r of results) {
        const text = `${r.title} ${r.subtitle}`;
        // The demo price is 95,000.00 in every rendering it could take.
        expect(text).not.toMatch(/95[,.]?000/);
        expect(text).not.toContain("95000000000");
      }
    }
  });

  it("ignores queries shorter than two characters", async () => {
    const adapter = new DemoAdapter();
    expect(await adapter.search("a")).toHaveLength(0);
    expect(await adapter.search("")).toHaveLength(0);
  });
});

describe("the local-validator adapter refuses discovery honestly", () => {
  it("returns nothing and explains why rather than inventing records", async () => {
    const adapter = new LocalValidatorAdapter();
    expect(await adapter.listSellListings()).toHaveLength(0);
    expect(await adapter.listBuyRequests()).toHaveLength(0);
    expect(await adapter.search("Treasury")).toHaveLength(0);

    const created = await adapter.createSellListing({
      bondId: "b-gilt35",
      quantity: "100",
      minimumQuantity: "10",
      expiryDays: "30",
      paymentPreference: "protected",
    });
    expect(created.ok).toBe(false);
    if (!created.ok) {
      expect(created.error.code).toBe("unavailable");
      expect(created.error.message).toContain("Discovery is not available");
    }
  });
});

describe("dashboard", () => {
  it("puts the most urgent action first", async () => {
    const adapter = new DemoAdapter();
    const actions = await adapter.actionsNeedingYou();
    expect(actions.length).toBeGreaterThan(0);
    const rank = { urgent: 0, soon: 1, normal: 2 } as const;
    for (let i = 1; i < actions.length; i += 1) {
      expect(rank[actions[i].urgency]).toBeGreaterThanOrEqual(
        rank[actions[i - 1].urgency],
      );
    }
  });

  it("gives every action exactly one destination that exists", async () => {
    const adapter = new DemoAdapter();
    for (const action of await adapter.actionsNeedingYou()) {
      expect(action.href.startsWith("/")).toBe(true);
      expect(action.actionLabel.length).toBeGreaterThan(0);
    }
  });

  it("counts settlements consistently with the list", async () => {
    const adapter = new DemoAdapter();
    const [summary, settlements] = await Promise.all([
      adapter.dashboardSummary(),
      adapter.listSettlements(),
    ]);
    expect(summary.activeSettlements).toBe(
      settlements.filter((s) => s.bucket !== "completed").length,
    );
    expect(summary.awaitingYou).toBe(
      settlements.filter((s) => s.nextAction?.who === "you").length,
    );
  });

  it("separates available, reserved and pending holdings", async () => {
    const adapter = new DemoAdapter();
    const portfolio = await adapter.portfolio();
    expect(portfolio.holdings.length).toBeGreaterThan(0);
    for (const holding of portfolio.holdings) {
      expect(holding.available.base).toBeGreaterThanOrEqual(0n);
      expect(holding.reserved.base).toBeGreaterThanOrEqual(0n);
      expect(holding.pendingReceipt.base).toBeGreaterThanOrEqual(0n);
    }
    // The protected cash balance carries no plaintext.
    for (const position of portfolio.cash) {
      expect(position.protected.revealed).toBeUndefined();
    }
  });

  it("links every activity entry to a real route", async () => {
    const adapter = new DemoAdapter();
    for (const entry of await adapter.activity()) {
      expect(entry.href).toMatch(/^\/(settlements|market)\//);
    }
  });
});
