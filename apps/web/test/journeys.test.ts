import { describe, expect, it } from "vitest";
import { DemoAdapter } from "@/lib/adapter/demo";
import { applySellFilters } from "@/lib/adapter/demo";
import { EMPTY_MARKET_FILTERS } from "@/lib/domain";

/**
 * The two end-to-end journeys, driven through the adapter exactly as the UI
 * drives it.
 *
 * These run against the real `DemoAdapter` with no mocking, so they exercise
 * the same code the screens do — filtering, validation, the refusal path, state
 * transitions and the resulting receipt data. A regression in any of those
 * breaks the journey rather than one isolated unit.
 */

describe("journey: discover a bond and settle it end to end", () => {
  it("explores, searches, requests terms, settles, is refused an underpayment, completes, returns and receipts", async () => {
    const adapter = new DemoAdapter();

    /* 1. Explore bonds ------------------------------------------------- */
    const allListings = await adapter.listSellListings();
    expect(allListings.length).toBeGreaterThan(0);

    /* 2. Search for a bond --------------------------------------------- */
    const found = await adapter.search("Mock Treasury Note 2035");
    expect(found.length).toBeGreaterThan(0);

    /* 3. Apply and reset market filters -------------------------------- */
    const government = applySellFilters(allListings, {
      ...EMPTY_MARKET_FILTERS,
      instrumentType: "government",
      eligibleOnly: true,
    });
    expect(government.length).toBeGreaterThan(0);
    expect(applySellFilters(allListings, EMPTY_MARKET_FILTERS).length).toBe(
      allListings.length,
    );

    /* 4. Open an opportunity ------------------------------------------- */
    const target = government.find((l) => !l.isYours)!;
    expect(target).toBeDefined();
    const opened = await adapter.getSellListing(target.id);
    expect(opened?.bond.name).toBe(target.bond.name);

    /* 5. Request private terms ------------------------------------------ */
    const terms = await adapter.requestTerms(
      target.id,
      target.minimumQuantity.base.toString(),
    );
    expect(terms.ok).toBe(true);

    /* 6. Create the settlement ------------------------------------------ */
    const now = await adapter.now();
    const created = await adapter.createSettlement({
      assetSoldMint: target.bond.mint,
      quantity: "100",
      otherParty: "BuYerInvestorMockAddressxxxxxxxxxxxxxxxxxxxx",
      paymentAssetMint: "CashMockUSDxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
      paymentAmount: "95000.00",
      amountReserved: "120000.00",
      expiresAt: now + 86_400,
    });
    expect(created.ok).toBe(true);
    if (!created.ok) return;
    const id = created.value.id;

    /* 7. Participant checks --------------------------------------------- */
    const checks = await adapter.checkParticipants({
      assetMint: target.bond.mint,
      parties: ["BuYerInvestorMockAddressxxxxxxxxxxxxxxxxxxxx"],
    });
    expect(checks[0].status).toBe("approved");

    /* 8. Review — the settlement carries no plaintext price -------------- */
    const review = await adapter.getSettlement(id);
    expect(review?.payment.kind).toBe("protected");
    expect(review?.payment.revealed).toBeUndefined();

    /* 9. Confirm and reserve -------------------------------------------- */
    expect((await adapter.advance(id, "confirm")).ok).toBe(true);
    const reserved = await adapter.advance(id, "reserve");
    expect(reserved.ok).toBe(true);
    if (reserved.ok) expect(reserved.value.amountReserved?.base).toBe(120_000_000_000n);

    /* 10. THE UNDERPAYMENT IS REFUSED, AND NOTHING MOVES ---------------- */
    const before = await adapter.getSettlement(id);
    const attack = await adapter.attemptUnderpayment(id);
    expect(attack.ok).toBe(false);
    if (!attack.ok) {
      expect(attack.error.message).toBe(
        "Payment rejected: the protected amount did not match the agreed price. No assets moved.",
      );
    }
    const after = await adapter.getSettlement(id);
    // Byte-for-byte identical: the refusal changed nothing at all.
    expect(JSON.stringify(after, replacer)).toBe(JSON.stringify(before, replacer));

    /* 11. The correct exchange succeeds --------------------------------- */
    const exchanged = await adapter.advance(id, "exchange");
    expect(exchanged.ok).toBe(true);
    if (exchanged.ok) {
      expect(exchanged.value.state).toBe("completed");
      expect(exchanged.value.stages.find((s) => s.id === "exchanged")?.state).toBe(
        "done",
      );
    }

    /* 12. Unused funds are returned ------------------------------------- */
    const returned = await adapter.advance(id, "return");
    expect(returned.ok).toBe(true);
    if (returned.ok) {
      expect(returned.value.amountReturned?.base).toBe(25_000_000_000n);
      expect(returned.value.state).toBe("funds-returned");
    }

    /* 13. The trade closes ---------------------------------------------- */
    const closed = await adapter.advance(id, "close");
    expect(closed.ok).toBe(true);
    if (closed.ok) {
      expect(closed.value.state).toBe("closed");
      expect(closed.value.bucket).toBe("completed");
      expect(closed.value.stages.every((s) => s.state === "done")).toBe(true);
    }

    /* 14. The receipt has what a receipt needs -------------------------- */
    const receipt = await adapter.getSettlement(id);
    expect(receipt?.quantity.base).toBe(100n);
    expect(receipt?.amountReturned?.base).toBe(25_000_000_000n);
    expect(receipt?.advanced.securityChecks.every((c) => c.passed)).toBe(true);
    // No fabricated signature anywhere in the completed settlement.
    expect(receipt?.advanced.transactions).toHaveLength(0);

    /* 15. The price is still only obtainable deliberately ---------------- */
    const revealed = await adapter.revealPayment(id);
    expect(revealed.ok).toBe(true);
    if (revealed.ok) expect(revealed.value.base).toBe(95_000_000_000n);
  });
});

describe("journey: post a request to buy and respond to it", () => {
  it("posts, finds it through search, responds with an offer, and reaches a settlement", async () => {
    const adapter = new DemoAdapter();

    /* 1. Post a request to buy ------------------------------------------ */
    const posted = await adapter.createBuyRequest({
      wantedIssuer: "Northway Utilities plc",
      instrumentType: "corporate",
      currency: "GBP",
      maturityFrom: "2032-01-01",
      maturityTo: "2034-12-31",
      quantity: "150",
      expiryDays: "21",
      paymentPreference: "protected",
    });
    expect(posted.ok).toBe(true);
    if (!posted.ok) return;

    /* 2. Find it through search ----------------------------------------- */
    const results = await adapter.search("Northway");
    const hit = results.find((r) => r.href === `/market/buy/${posted.value.id}`);
    expect(hit).toBeDefined();
    expect(hit?.kind).toBe("buy");

    /* 3. Open it --------------------------------------------------------- */
    const request = await adapter.getBuyRequest(posted.value.id);
    expect(request?.isYours).toBe(true);
    expect(request?.quantityWanted.base).toBe(150n);
    expect(request?.source).toBe("demo");

    /* 4. Respond with an offer ------------------------------------------- */
    const offer = await adapter.respondToRequest(posted.value.id, "150");
    expect(offer.ok).toBe(true);

    /* 5. The offer shows up in activity, linking back to the request ----- */
    const activity = await adapter.activity();
    const entry = activity.find((a) => a.href === `/market/buy/${posted.value.id}`);
    expect(entry).toBeDefined();

    /* 6. Agreeing privately then settling reaches a real settlement ------ */
    const now = await adapter.now();
    const settlement = await adapter.createSettlement({
      assetSoldMint: "BondMockUtility33xxxxxxxxxxxxxxxxxxxxxxxxxx",
      quantity: "150",
      otherParty: "CalderPensionTrusteesMockAddressxxxxxxxxxxxx",
      paymentAssetMint: "CashMockUSDxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
      paymentAmount: "141000.00",
      amountReserved: "160000.00",
      expiresAt: now + 86_400,
    });
    expect(settlement.ok).toBe(true);
    if (!settlement.ok) return;

    const opened = await adapter.getSettlement(settlement.value.id);
    expect(opened?.quantity.base).toBe(150n);
    expect(opened?.payment.kind).toBe("protected");
  });

  it("refuses an offer with no quantity", async () => {
    const adapter = new DemoAdapter();
    const [request] = await adapter.listBuyRequests();
    const result = await adapter.respondToRequest(request.id, "0");
    expect(result.ok).toBe(false);
  });
});

/** `bigint` is not JSON-serialisable; render it for the comparison. */
function replacer(_key: string, value: unknown) {
  return typeof value === "bigint" ? value.toString() : value;
}
