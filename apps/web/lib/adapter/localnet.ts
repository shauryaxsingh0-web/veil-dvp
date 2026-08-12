/**
 * The local-validator adapter.
 *
 * **Not yet wired to a validator, and it says so on every call.**
 *
 * This is the honest shape of the thing rather than a stub that returns
 * plausible data. Every method returns `unavailable` with a message the UI
 * shows verbatim, so the difference between "connected to the local validator"
 * and "not connected" is visible in the product instead of hidden behind
 * fixtures. Returning demo data from here would be exactly the leak the adapter
 * boundary exists to prevent.
 *
 * ## What connecting it requires
 *
 * The programs are deployed and driven end to end today by
 * `scripts/run-m4-integrated-settlement.sh`, whose harness
 * (`tests/src/bin/integrated.rs`) is the reference for every call below. The
 * work to make this live is:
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
 * Item 3 is why this is not a weekend of plumbing, and why the demo adapter
 * exists rather than a half-connected real one.
 */

import type {
  Asset,
  ParticipantCheck,
  Settlement,
  SettlementDraft,
  TokenAmount,
} from "@/lib/domain";
import type {
  AdapterError,
  NetworkStatus,
  Result,
  VeilAdapter,
} from "@/lib/adapter/types";

const NOT_CONNECTED: AdapterError = {
  code: "unavailable",
  message:
    "The local validator connection is not available in this build. Switch to Demo to explore the product.",
  detail:
    "Browser proof generation requires solana-zk-sdk 7.0.1 compiled to WebAssembly; the version the programs are pinned to cannot produce proofs the ZK ElGamal Proof program accepts. Until that is built, this adapter reports unavailable rather than returning example data.",
};

function unavailable<T>(): Result<T> {
  return { ok: false, error: NOT_CONNECTED };
}

export class LocalnetAdapter implements VeilAdapter {
  readonly source = "localnet" as const;

  async network(): Promise<NetworkStatus> {
    return {
      label: "Local validator",
      kind: "localnet",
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
}
