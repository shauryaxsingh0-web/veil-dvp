import { describe, expect, it } from "vitest";
import { formatAmount, parseAmount, shortAddress } from "@/lib/format";

describe("amount formatting", () => {
  it("keeps full precision above Number.MAX_SAFE_INTEGER", () => {
    // 9,007,199,254.740993 mUSD in base units — one past the point where a
    // JavaScript `number` starts losing integer precision. This is the bug the
    // bigint domain exists to prevent.
    const amount = { base: 9_007_199_254_740_993n, decimals: 6, symbol: "mUSD" };
    expect(formatAmount(amount)).toBe("9,007,199,254.740993 mUSD");
  });

  it("renders money to at least two decimal places", () => {
    expect(formatAmount({ base: 95_000_000_000n, decimals: 6, symbol: "mUSD" })).toBe(
      "95,000.00 mUSD",
    );
  });

  it("renders whole-unit assets without a decimal point", () => {
    expect(formatAmount({ base: 100n, decimals: 0, symbol: "GILT-35" })).toBe(
      "100 GILT-35",
    );
  });
});

describe("amount parsing", () => {
  it("accepts grouped input", () => {
    const result = parseAmount("95,000.50", 6);
    expect(result.ok && result.base).toBe(95_000_500_000n);
  });

  it("rejects more decimals than the asset supports", () => {
    const result = parseAmount("1.5", 0);
    expect(result.ok).toBe(false);
  });

  it("rejects zero and non-numeric input", () => {
    expect(parseAmount("0", 6).ok).toBe(false);
    expect(parseAmount("abc", 6).ok).toBe(false);
    expect(parseAmount("", 6).ok).toBe(false);
  });
});

describe("address display", () => {
  it("shortens long keys but never invents characters", () => {
    const full = "Bc5EE7Ctgi6xL3y4xTUwaDCBWsBTHKCJmaJx3c2jj6Jd";
    const short = shortAddress(full);
    expect(short.startsWith("Bc5E")).toBe(true);
    expect(short.endsWith("j6Jd")).toBe(true);
    expect(short.length).toBeLessThan(full.length);
  });

  it("leaves short strings alone", () => {
    expect(shortAddress("abc")).toBe("abc");
  });
});
