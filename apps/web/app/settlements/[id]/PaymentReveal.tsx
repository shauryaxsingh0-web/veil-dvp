"use client";

import { ProtectedValue } from "@/components/ui/ProtectedValue";
import { getAdapter } from "@/lib/adapter";
import type { TokenAmount } from "@/lib/domain";

/**
 * Wires the masked payment amount to an explicit, on-demand fetch.
 *
 * The plaintext is requested only when the user presses "Reveal privately", and
 * it arrives through its own adapter call rather than inside the settlement
 * object that rendered this page — so it never travels through the route, a
 * cache, or a serialised server payload.
 */
export function PaymentReveal({ id }: { readonly id: string }) {
  async function reveal(): Promise<TokenAmount | undefined> {
    const result = await getAdapter().revealPayment(id);
    return result.ok ? result.value : undefined;
  }
  return <ProtectedValue onReveal={reveal} />;
}
