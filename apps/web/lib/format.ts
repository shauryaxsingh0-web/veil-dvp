/**
 * Formatting helpers.
 *
 * Amounts are `bigint` base units everywhere in the domain and become strings
 * only here. No `Number()` on a base-unit value: a six-decimal cash token
 * exceeds `Number.MAX_SAFE_INTEGER` at 9,007,199,254 units, and silently losing
 * the low digits of a settlement amount is exactly the class of bug this
 * project exists to avoid.
 */

import type { TokenAmount } from "@/lib/domain";

/** `95000000000` at 6 decimals -> `"95,000.00"`. */
export function formatAmount(
  amount: TokenAmount,
  options: { readonly withSymbol?: boolean } = {},
): string {
  const { base, decimals, symbol } = amount;
  const negative = base < 0n;
  const magnitude = negative ? -base : base;

  const divisor = 10n ** BigInt(decimals);
  const whole = magnitude / divisor;
  const fraction = magnitude % divisor;

  const wholeText = whole.toLocaleString("en-GB");

  let text: string;
  if (decimals === 0) {
    text = wholeText;
  } else {
    // Pad to full precision, then trim to at least two places so money reads
    // like money and whole units do not display as "95,000".
    const padded = fraction.toString().padStart(decimals, "0");
    const trimmed = padded.replace(/0+$/, "");
    const shown = trimmed.length < 2 ? padded.slice(0, 2) : trimmed;
    text = `${wholeText}.${shown}`;
  }

  const signed = negative ? `−${text}` : text;
  return options.withSymbol === false ? signed : `${signed} ${symbol}`;
}

/** Parse user input like `"95,000.50"` into base units. Rejects nonsense. */
export function parseAmount(
  input: string,
  decimals: number,
):
  | { readonly ok: true; readonly base: bigint }
  | { readonly ok: false; readonly reason: string } {
  const cleaned = input.trim().replace(/,/g, "");
  if (cleaned === "") return { ok: false, reason: "Enter an amount." };
  if (!/^\d*\.?\d*$/.test(cleaned)) {
    return { ok: false, reason: "Use digits only, for example 95000.00" };
  }

  const [wholePart = "", fractionPart = ""] = cleaned.split(".");
  if (fractionPart.length > decimals) {
    return {
      ok: false,
      reason:
        decimals === 0
          ? "This asset is whole units only."
          : `This asset supports at most ${decimals} decimal places.`,
    };
  }

  const padded = fractionPart.padEnd(decimals, "0");
  const digits = `${wholePart === "" ? "0" : wholePart}${padded}`;
  let base: bigint;
  try {
    base = BigInt(digits);
  } catch {
    return { ok: false, reason: "That amount could not be read." };
  }
  if (base <= 0n) return { ok: false, reason: "Enter an amount greater than zero." };
  return { ok: true, base };
}

/**
 * Shorten a Solana address for display: `Bc5EE7…jj6Jd`.
 *
 * The full value is always available — every place this is used renders the
 * complete address in a `title` and in Advanced details, so nothing is hidden,
 * only made readable.
 */
export function shortAddress(address: string, lead = 4, tail = 4): string {
  if (address.length <= lead + tail + 1) return address;
  return `${address.slice(0, lead)}…${address.slice(-tail)}`;
}

/** A party's display name, never invented — falls back to a short address. */
export function partyLabel(party: { name?: string; address: string }): string {
  return party.name ?? shortAddress(party.address, 6, 6);
}

const DATE_FORMAT = new Intl.DateTimeFormat("en-GB", {
  day: "numeric",
  month: "short",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

export function formatTimestamp(unixSeconds: number): string {
  return DATE_FORMAT.format(new Date(unixSeconds * 1000));
}

/** "in 58 minutes", "3 days ago" — relative to a caller-supplied now. */
export function formatRelative(unixSeconds: number, nowSeconds: number): string {
  const delta = unixSeconds - nowSeconds;
  const abs = Math.abs(delta);
  const rtf = new Intl.RelativeTimeFormat("en-GB", { numeric: "auto" });

  if (abs < 60) return rtf.format(Math.trunc(delta), "second");
  if (abs < 3600) return rtf.format(Math.trunc(delta / 60), "minute");
  if (abs < 86400) return rtf.format(Math.trunc(delta / 3600), "hour");
  return rtf.format(Math.trunc(delta / 86400), "day");
}

/** Lamports to SOL, for rent figures in Advanced details. */
export function formatLamports(lamports: number): string {
  return `${(lamports / 1_000_000_000).toLocaleString("en-GB", {
    minimumFractionDigits: 4,
    maximumFractionDigits: 4,
  })} SOL`;
}
