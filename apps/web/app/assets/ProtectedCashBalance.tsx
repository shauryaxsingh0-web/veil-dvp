"use client";

import { ProtectedValue } from "@/components/ui/ProtectedValue";

/**
 * The confidential portion of the settlement cash.
 *
 * Masked, and **not revealable from this screen**. A portfolio total is an
 * aggregate across trades, so revealing it here would leak more than any single
 * counterparty is entitled to see. The per-settlement reveal on a settlement
 * page is the right place, and it is scoped to that one trade.
 */
export function ProtectedCashBalance() {
  return (
    <ProtectedValue
      label="Protected balance"
      canReveal={false}
      unavailableNote="Revealed per settlement, not in total"
      onReveal={async () => undefined}
    />
  );
}
