/**
 * Adapter registry.
 *
 * One place decides which implementation the application talks to, and the
 * choice is surfaced in the UI by the network indicator. Screens never import
 * `demo.ts` or `localnet.ts` directly — that is what keeps demo data from
 * reaching a screen that believes it is talking to a validator.
 */

import { DemoAdapter } from "@/lib/adapter/demo";
import { LocalnetAdapter } from "@/lib/adapter/localnet";
import type { VeilAdapter } from "@/lib/adapter/types";

export type AdapterId = "demo" | "localnet";

/**
 * Demo is the default because it is the only one that works end to end today.
 * `NEXT_PUBLIC_VEIL_ADAPTER=localnet` selects the real one, which currently
 * reports itself unavailable rather than pretending.
 */
export const DEFAULT_ADAPTER: AdapterId =
  process.env.NEXT_PUBLIC_VEIL_ADAPTER === "localnet" ? "localnet" : "demo";

const instances: Record<AdapterId, VeilAdapter> = {
  demo: new DemoAdapter(),
  localnet: new LocalnetAdapter(),
};

export function getAdapter(id: AdapterId = DEFAULT_ADAPTER): VeilAdapter {
  return instances[id];
}

export type { VeilAdapter } from "@/lib/adapter/types";
