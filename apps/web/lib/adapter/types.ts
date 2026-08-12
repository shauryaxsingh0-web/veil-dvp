/**
 * The adapter boundary.
 *
 * Exactly one interface, two implementations:
 *
 *   demo      deterministic, in-memory, for presenting the product
 *   localnet  a real isolated local validator running the deployed programs
 *
 * The rules that make this boundary worth having:
 *
 *  1. Every value that reaches the UI carries a `source`, and the UI shows it.
 *     There is no unlabelled state.
 *  2. The demo adapter never invents a transaction signature. Where a real
 *     adapter would return one, it returns `undefined`, and the UI says the
 *     step was simulated rather than pretending it settled on Solana.
 *  3. Demo data is constructed inside `demo.ts` and nowhere else. Nothing
 *     imports it except the adapter registry.
 *  4. The confidential payment amount is never returned in a shape that could
 *     be persisted. `reveal()` is a separate, explicit call.
 */

import type {
  Asset,
  ParticipantCheck,
  Settlement,
  SettlementDraft,
  TokenAmount,
} from "@/lib/domain";

/** Which chain, in the user's terms. */
export interface NetworkStatus {
  readonly label: string;
  readonly kind: "demo" | "localnet" | "devnet";
  readonly connected: boolean;
  /** Plain-language note shown next to the indicator. */
  readonly note: string;
  /** True when the protocol's emergency stop is engaged. */
  readonly paused: boolean;
}

/** A failure the UI must present, never an exception the user sees raw. */
export interface AdapterError {
  readonly code:
    | "not-connected"
    | "network-mismatch"
    | "wallet-rejected"
    | "validation"
    | "rejected-by-protocol"
    | "unavailable"
    | "unknown";
  /** Plain language, already suitable for display. */
  readonly message: string;
  /** Optional detail for the Advanced details panel. */
  readonly detail?: string;
}

export type Result<T> =
  | { readonly ok: true; readonly value: T }
  | { readonly ok: false; readonly error: AdapterError };

export interface VeilAdapter {
  readonly source: "demo" | "localnet";

  network(): Promise<NetworkStatus>;

  /**
   * The clock this adapter reasons about, in Unix seconds.
   *
   * Not `Date.now()` at the call site: the demo adapter has a fixed clock (so
   * the same click order always renders the same screen) and a real adapter
   * must use the cluster's block time, which is what quote expiry is compared
   * against on chain. Reading the host clock in a component is also impure and
   * React rightly refuses it.
   */
  now(): Promise<number>;

  listAssets(): Promise<readonly Asset[]>;

  listSettlements(): Promise<readonly Settlement[]>;

  getSettlement(id: string): Promise<Settlement | undefined>;

  checkParticipants(input: {
    readonly assetMint: string;
    readonly parties: readonly string[];
  }): Promise<readonly ParticipantCheck[]>;

  createSettlement(draft: SettlementDraft): Promise<Result<{ id: string }>>;

  /**
   * Reveal the protected payment amount to the local key holder.
   *
   * Separate from `getSettlement` on purpose: the amount must never travel
   * inside the object that populates a list, a route, or a cache.
   */
  revealPayment(id: string): Promise<Result<TokenAmount>>;

  /** Advance a settlement one step. Used by the guided demo. */
  advance(
    id: string,
    step: "confirm" | "reserve" | "verify" | "exchange" | "return" | "close",
  ): Promise<Result<Settlement>>;

  /**
   * Deliberately submit less than the agreed price.
   *
   * This exists because refusing it is the product's central security claim,
   * and a claim nobody can watch fail is not evidence.
   */
  attemptUnderpayment(id: string): Promise<Result<never>>;
}
