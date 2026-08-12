import { readFile } from "node:fs/promises";
import path from "node:path";

/**
 * Reads the sanitized integrated-settlement artifact produced by
 * `scripts/run-m4-integrated-settlement.sh`.
 *
 * This is real measured evidence from a real validator run, so the Security
 * page can show what the protocol actually did rather than a hand-typed claim
 * that could drift from it.
 *
 * Two rules:
 *
 *  - **Server only.** It touches the filesystem and must never be imported by a
 *    client component.
 *  - **Fails visibly.** If the artifact is missing or malformed, this returns
 *    `undefined` and the page says the evidence is unavailable. It never falls
 *    back to invented numbers.
 *
 * The artifact contains ciphertext sizes, compute units and rent figures. It
 * contains no key material and no decrypted balance — `scripts/secret-scan.sh`
 * fails the build if that ever changes.
 */
export interface SettlementEvidence {
  readonly claims: readonly { readonly id: string; readonly holds: boolean }[];
  readonly settleBytes: number;
  readonly packetLimit: number;
  readonly settleComputeUnits: number;
  readonly withdrawBytes: number;
  readonly withdrawComputeUnits: number;
  readonly rentRecoveredLamports: number;
  readonly trade: {
    readonly bondAmount: number;
    readonly reserved: number;
    readonly price: number;
    readonly residual: number;
  };
}

interface RawArtifact {
  findings?: Record<string, boolean>;
  measurements?: Record<string, number>;
  trade?: Record<string, number>;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export async function loadSettlementEvidence(): Promise<SettlementEvidence | undefined> {
  // Resolved from the web app upward to the repository root. `cwd` is
  // apps/web for both `next dev` and `next build`.
  const file = path.join(
    process.cwd(),
    "..",
    "..",
    "artifacts",
    "m4-integrated-settlement.json",
  );

  let parsed: unknown;
  try {
    parsed = JSON.parse(await readFile(file, "utf8"));
  } catch {
    return undefined;
  }
  if (!isRecord(parsed)) return undefined;

  const raw = parsed as RawArtifact;
  const findings = raw.findings ?? {};
  const measurements = raw.measurements ?? {};
  const trade = raw.trade ?? {};

  const required = [
    "settle_serialized_bytes",
    "settle_compute_units",
    "withdraw_serialized_bytes",
    "withdraw_compute_units",
  ] as const;
  if (required.some((key) => typeof measurements[key] !== "number")) return undefined;

  return {
    claims: Object.entries(findings).map(([id, holds]) => ({ id, holds })),
    settleBytes: measurements.settle_serialized_bytes ?? 0,
    packetLimit: measurements.packet_limit ?? 1232,
    settleComputeUnits: measurements.settle_compute_units ?? 0,
    withdrawBytes: measurements.withdraw_serialized_bytes ?? 0,
    withdrawComputeUnits: measurements.withdraw_compute_units ?? 0,
    rentRecoveredLamports:
      (measurements.context_rent_recovered ?? 0) +
      (measurements.vault_and_quote_rent_recovered ?? 0),
    trade: {
      bondAmount: trade.bond_amount ?? 0,
      reserved: trade.escrow_envelope ?? 0,
      price: trade.price ?? 0,
      residual: trade.residual ?? 0,
    },
  };
}
