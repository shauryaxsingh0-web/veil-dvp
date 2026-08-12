/**
 * The local-validator adapter.
 *
 * **Not yet wired to a validator, and it says so on every call.**
 *
 * This is the honest shape of the thing rather than a stub that returns
 * plausible data. Read methods return empty and write methods return
 * `unavailable` with a message the UI shows verbatim, so the difference between
 * "connected to the local validator" and "not connected" is visible in the
 * product instead of hidden behind fixtures. Returning demo data from here would
 * be exactly the leak the adapter boundary exists to prevent.
 *
 * ## What connecting it requires
 *
 * The programs are deployed and driven end to end today by
 * `scripts/run-m4-integrated-settlement.sh`, whose harness
 * (`tests/src/bin/integrated.rs`) is the reference for every settlement call:
 *
 *  1. A JSON-RPC client against `http://127.0.0.1:8981` (the port that script
 *     uses), reading accounts and submitting transactions.
 *  2. Anchor instruction encoding from `target/idl/veil_settlement.json`.
 *  3. **Proof generation in the browser**, which is the hard part: it needs
 *     `solana-zk-sdk 7.0.1` compiled to WebAssembly. The 4.0.0 family the
 *     programs are pinned to produces proofs the ZK program rejects outright —
 *     the Fiat–Shamir transcript changed between the two, measured, not
 *     inferred. See `CLAUDE.md`.
 *  4. A wallet adapter for signing.
 *
 * ## Discovery will never come from here
 *
 * Listings and buy requests are a noticeboard, not protocol state. The
 * settlement programs have no discovery model at all, so a real adapter would
 * need a separate off-chain service. Until one exists these methods return
 * empty rather than pretending — which is why the market is labelled `Demo`.
 */

import type {
  Asset,
  Bond,
  BuyRequest,
  DashboardSummary,
  ParticipantCheck,
  PortfolioSummary,
  SearchResult,
  SellListing,
  Settlement,
  SettlementActivity,
  SettlementDraft,
  TokenAmount,
  UserAction,
} from "@/lib/domain";
import type {
  AdapterError,
  BuyRequestDraft,
  NetworkStatus,
  Result,
  SellListingDraft,
  VeilAdapter,
} from "@/lib/adapter/types";

const NOT_CONNECTED: AdapterError = {
  code: "unavailable",
  message:
    "The local validator connection is not available in this build. Switch to Demo to explore the product.",
  detail:
    "Browser proof generation requires solana-zk-sdk 7.0.1 compiled to WebAssembly; the version the programs are pinned to cannot produce proofs the ZK ElGamal Proof program accepts. Until that is built, this adapter reports unavailable rather than returning example data.",
};

const NO_DISCOVERY: AdapterError = {
  code: "unavailable",
  message:
    "Discovery is not available from the local validator. The settlement programs have no listings or requests — that would need a separate service.",
  detail:
    "Listings and buy requests are a noticeboard, not protocol state. Nothing on chain records them, so a real adapter cannot invent them.",
};

function unavailable<T>(error: AdapterError = NOT_CONNECTED): Result<T> {
  return { ok: false, error };
}

export class LocalValidatorAdapter implements VeilAdapter {
  readonly source = "local-validator" as const;

  async network(): Promise<NetworkStatus> {
    return {
      label: "Local validator",
      kind: "local-validator",
      connected: false,
      note: "Not connected in this build. The programs run today via scripts/run-m4-integrated-settlement.sh.",
      paused: false,
    };
  }

  async now(): Promise<number> {
    // Would be the cluster block time. Without a connection the host clock is
    // the only available answer, and callers only use it for relative labels.
    return Math.floor(Date.now() / 1000);
  }

  async listAssets(): Promise<readonly Asset[]> {
    return [];
  }

  async listBonds(): Promise<readonly Bond[]> {
    return [];
  }

  async listSettlements(): Promise<readonly Settlement[]> {
    return [];
  }

  async getSettlement(): Promise<Settlement | undefined> {
    return undefined;
  }

  async checkParticipants(): Promise<readonly ParticipantCheck[]> {
    return [];
  }

  async createSettlement(_draft: SettlementDraft): Promise<Result<{ id: string }>> {
    return unavailable();
  }

  async revealPayment(_id: string): Promise<Result<TokenAmount>> {
    return unavailable();
  }

  async advance(): Promise<Result<Settlement>> {
    return unavailable();
  }

  async attemptUnderpayment(): Promise<Result<never>> {
    return unavailable();
  }

  /* ------------------------------------------------------- discovery -- */

  async listSellListings(): Promise<readonly SellListing[]> {
    return [];
  }

  async listBuyRequests(): Promise<readonly BuyRequest[]> {
    return [];
  }

  async getSellListing(_id: string): Promise<SellListing | undefined> {
    return undefined;
  }

  async getBuyRequest(_id: string): Promise<BuyRequest | undefined> {
    return undefined;
  }

  // The parameters are declared and unused on purpose: matching the interface
  // exactly means a caller can swap adapters without changing a call site.
  async createSellListing(_draft: SellListingDraft): Promise<Result<{ id: string }>> {
    return unavailable(NO_DISCOVERY);
  }

  async createBuyRequest(_draft: BuyRequestDraft): Promise<Result<{ id: string }>> {
    return unavailable(NO_DISCOVERY);
  }

  async requestTerms(
    _listingId: string,
    _quantity: string,
  ): Promise<Result<{ id: string }>> {
    return unavailable(NO_DISCOVERY);
  }

  async respondToRequest(
    _requestId: string,
    _quantity: string,
  ): Promise<Result<{ id: string }>> {
    return unavailable(NO_DISCOVERY);
  }

  /* --------------------------------------------- dashboard and search -- */

  async search(_query: string): Promise<readonly SearchResult[]> {
    return [];
  }

  async portfolio(): Promise<PortfolioSummary> {
    return { holdings: [], cash: [], source: "local-validator" };
  }

  async activity(): Promise<readonly SettlementActivity[]> {
    return [];
  }

  async actionsNeedingYou(): Promise<readonly UserAction[]> {
    return [];
  }

  async dashboardSummary(): Promise<DashboardSummary> {
    return { activeSettlements: 0, awaitingYou: 0, completedThisMonth: 0, bondsHeld: 0 };
  }
}
