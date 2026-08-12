import { describe, expect, it } from "vitest";
import { DemoAdapter } from "@/lib/adapter/demo";
import { LocalValidatorAdapter } from "@/lib/adapter/localnet";

describe("the demo adapter", () => {
  it("labels itself as demo, never as a validator", async () => {
    const adapter = new DemoAdapter();
    expect(adapter.source).toBe("demo");
    const settlements = await adapter.listSettlements();
    expect(settlements.every((s) => s.source === "demo")).toBe(true);
  });

  it("never invents a transaction signature", async () => {
    const adapter = new DemoAdapter();
    for (const settlement of await adapter.listSettlements()) {
      expect(settlement.advanced.transactions).toHaveLength(0);
      for (const stage of settlement.stages) {
        expect(stage.signature).toBeUndefined();
      }
    }
  });

  it("does not put the protected amount on the settlement object", async () => {
    const adapter = new DemoAdapter();
    const [settlement] = await adapter.listSettlements();
    expect(settlement.payment.kind).toBe("protected");
    expect(settlement.payment.revealed).toBeUndefined();
    // The whole serialised object must not contain the price anywhere.
    expect(
      JSON.stringify(settlement, (_k, v) => (typeof v === "bigint" ? v.toString() : v)),
    ).not.toContain("95000000000");
  });

  it("hands out the protected amount only through revealPayment", async () => {
    const adapter = new DemoAdapter();
    const [settlement] = await adapter.listSettlements();
    const result = await adapter.revealPayment(settlement.id);
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.value.base).toBe(95_000_000_000n);
  });

  it("is deterministic — the same clock on every call", async () => {
    const adapter = new DemoAdapter();
    expect(await adapter.now()).toBe(await adapter.now());
  });

  it("refuses an underpayment with the exact product wording", async () => {
    const adapter = new DemoAdapter();
    const [settlement] = await adapter.listSettlements();
    const result = await adapter.attemptUnderpayment(settlement.id);
    expect(result.ok).toBe(false);
    if (!result.ok) {
      expect(result.error.code).toBe("rejected-by-protocol");
      expect(result.error.message).toBe(
        "Payment rejected: the protected amount did not match the agreed price. No assets moved.",
      );
    }
  });

  it("fails a participant check for an unapproved address", async () => {
    const adapter = new DemoAdapter();
    const [asset] = await adapter.listAssets();
    const checks = await adapter.checkParticipants({
      assetMint: asset.mint,
      parties: ["BuYerNotApprovedMockAddressxxxxxxxxxxxxxxxx0"],
    });
    expect(checks[0].status).toBe("not-approved");
  });
});

describe("the local-validator adapter", () => {
  it("reports itself unavailable rather than returning demo data", async () => {
    const adapter = new LocalValidatorAdapter();
    expect(adapter.source).toBe("local-validator");
    expect(await adapter.listSettlements()).toHaveLength(0);

    const created = await adapter.createSettlement({
      assetSoldMint: "x",
      quantity: "1",
      otherParty: "y",
      paymentAssetMint: "z",
      paymentAmount: "1",
      amountReserved: "1",
      expiresAt: 0,
    });
    expect(created.ok).toBe(false);
    if (!created.ok) expect(created.error.code).toBe("unavailable");
  });

  it("says it is not connected", async () => {
    const network = await new LocalValidatorAdapter().network();
    expect(network.connected).toBe(false);
  });
});
