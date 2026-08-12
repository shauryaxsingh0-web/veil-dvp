/**
 * The deterministic demo adapter.
 *
 * This is the **only** file in the application permitted to construct example
 * data. Nothing imports it except the adapter registry, so a demo value cannot
 * reach a screen that believes it is talking to a validator.
 *
 * Three rules it does not break:
 *
 *  1. **No invented transaction signatures.** A real settlement produces a
 *     base58 signature; a simulated one produces `undefined`, and the UI says
 *     "simulated" rather than showing a plausible-looking lie. There is not one
 *     fake signature in this file.
 *  2. **Deterministic.** No `Math.random`, no `Date.now` at module scope. The
 *     same click order always produces the same screen, which is what makes it
 *     safe to present live.
 *  3. **The protected amount is never in the settlement object.** It lives in a
 *     private map and is only handed out by `revealPayment`, one settlement at
 *     a time, on an explicit user action.
 *
 * The numbers mirror the real measured settlement in
 * `artifacts/m4-integrated-settlement.json`: 100 bonds against a protected
 * 95,000.00 price, reserved inside a 120,000.00 envelope, leaving 25,000.00 to
 * return. Using the real trade means the demo cannot drift from what the
 * protocol actually did.
 */

import type {
  Asset,
  ParticipantCheck,
  Settlement,
  SettlementDraft,
  Stage,
  StageId,
  TokenAmount,
} from "@/lib/domain";
import type {
  AdapterError,
  NetworkStatus,
  Result,
  VeilAdapter,
} from "@/lib/adapter/types";

/* ------------------------------------------------------------- constants -- */

/** Fixed clock. A demo that shifts with the wall clock is not reproducible. */
const DEMO_NOW = 1_786_000_000;

const BOND: Asset = {
  mint: "BondMockGiLt2035xxxxxxxxxxxxxxxxxxxxxxxxxxx",
  symbol: "GILT-35",
  name: "Mock Treasury Note 2035",
  decimals: 0,
  participantChecks: true,
  supportsProtectedAmounts: false,
};

const CASH: Asset = {
  mint: "CashMockUSDxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
  symbol: "mUSD",
  name: "Mock Settlement Dollar",
  decimals: 6,
  participantChecks: false,
  supportsProtectedAmounts: true,
};

const SELLER = {
  address: "SeLLerDeaLerMockAddressxxxxxxxxxxxxxxxxxxxxx",
  name: "Northgate Securities",
};
const BUYER = {
  address: "BuYerInvestorMockAddressxxxxxxxxxxxxxxxxxxxx",
  name: "Ravensbourne Asset Management",
};

const bonds = (n: number): TokenAmount => ({
  base: BigInt(n),
  decimals: 0,
  symbol: BOND.symbol,
});
const cash = (units: string): TokenAmount => ({
  base: BigInt(units),
  decimals: 6,
  symbol: CASH.symbol,
});

/** The real programs, from `CLAUDE.md`. Real ids; no transaction is claimed. */
const SETTLEMENT_PROGRAM = "Bc5EE7Ctgi6xL3y4xTUwaDCBWsBTHKCJmaJx3c2jj6Jd";
const PARTICIPANT_PROGRAM = "Bn2RkCrgNpEQMavpvk8CwXw7NRX4wEgccUtQDJxAYHFV";

/* ------------------------------------------------------------- authoring -- */

const STAGE_TEXT: Record<
  StageId,
  { title: string; note: string; where: Stage["where"]; visibility: Stage["visibility"] }
> = {
  created: {
    title: "Settlement created",
    note: "The seller set the terms and reserved the asset being sold.",
    where: "on-chain",
    visibility: "public",
  },
  confirmed: {
    title: "Other party confirmed",
    note: "The buyer agreed to the terms and passed their participant checks.",
    where: "on-chain",
    visibility: "public",
  },
  reserved: {
    title: "Funds reserved",
    note: "The buyer's payment was moved into a secure trade account and protected.",
    where: "on-chain",
    visibility: "protected",
  },
  verified: {
    title: "Privacy verified",
    note: "The program confirmed the correct amount would be paid, without publishing it.",
    where: "on-chain",
    visibility: "protected",
  },
  exchanged: {
    title: "Exchange completed",
    note: "The asset and the payment moved together in a single step.",
    where: "on-chain",
    visibility: "protected",
  },
  returned: {
    title: "Unused funds returned",
    note: "Everything reserved but not spent went back to the buyer.",
    where: "on-chain",
    visibility: "public",
  },
  closed: {
    title: "Trade closed",
    note: "The secure trade accounts were closed and their deposits refunded.",
    where: "on-chain",
    visibility: "public",
  },
};

function buildStages(reached: StageId | null, failedAt?: StageId): Stage[] {
  const order: StageId[] = [
    "created",
    "confirmed",
    "reserved",
    "verified",
    "exchanged",
    "returned",
    "closed",
  ];
  const reachedIndex = reached === null ? -1 : order.indexOf(reached);

  return order.map((id, index) => {
    const text = STAGE_TEXT[id];
    let state: Stage["state"];
    if (failedAt === id) state = "failed";
    else if (index <= reachedIndex) state = "done";
    else if (index === reachedIndex + 1) state = "active";
    else state = "pending";

    return {
      id,
      title: text.title,
      note: text.note,
      where: text.where,
      visibility: text.visibility,
      state,
      // Demo timestamps step backwards from the fixed clock so the order reads
      // correctly. No signature: nothing here happened on a chain.
      at: state === "done" ? DEMO_NOW - (reachedIndex - index + 1) * 900 : undefined,
    };
  });
}

const SECURITY_CHECKS = [
  {
    id: "atomic",
    claim: "Both sides exchanged together",
    passed: true,
    invariant: "INV-01",
  },
  {
    id: "exact",
    claim: "The exact agreed payment was verified",
    passed: true,
    invariant: "INV-22",
  },
  {
    id: "replay",
    claim: "The completed trade cannot be reused",
    passed: true,
    invariant: "INV-06",
  },
  {
    id: "eligible",
    claim: "Only approved participants received the asset",
    passed: true,
    invariant: "INV-05",
  },
  {
    id: "custody",
    claim: "No open-ended access to anyone's wallet",
    passed: true,
    invariant: "INV-14",
  },
  {
    id: "recovery",
    claim: "Unused funds were returned in full",
    passed: true,
    invariant: "INV-19",
  },
] as const;

const PRIVACY_VERIFICATIONS = [
  {
    id: "pv-1",
    purpose: "Confirms the payer really holds the balance they are spending",
    status: "closed" as const,
    technicalName: "CiphertextCommitmentEquality",
  },
  {
    id: "pv-2",
    purpose: "Confirms the protected amounts are well formed for every party",
    status: "closed" as const,
    technicalName: "BatchedGroupedCiphertext3HandlesValidity",
  },
  {
    id: "pv-3",
    purpose: "Confirms no value was created out of nothing",
    status: "closed" as const,
    technicalName: "BatchedRangeProofU128",
  },
  {
    id: "pv-4",
    purpose: "Confirms the payment equals the agreed price — the key check",
    status: "closed" as const,
    technicalName: "CiphertextCiphertextEquality",
  },
];

function advanced(reference: string) {
  return {
    settlementProgramId: SETTLEMENT_PROGRAM,
    participantProgramId: PARTICIPANT_PROGRAM,
    tradeFingerprint: `demo-fingerprint-${reference.toLowerCase()}`,
    accounts: {
      settlementRecord: "5LzE1qPBoabXB6FXhrzyJNg9WyVMAZhNKWnqKjziUqvz",
      secureAssetAccount: "Fje528R8Bs5ZH6EukM7Xg3dGhrkcJoVHit4DUYqgQmjL",
      securePaymentAccount: "5nxd1Hat8LR2zBBQtfmW778zRmyAR8tG4yfjeXpBEjnM",
    },
    privacyVerifications: PRIVACY_VERIFICATIONS,
    // Empty, and deliberately so: no demo action produced a transaction.
    transactions: [],
    securityChecks: SECURITY_CHECKS.map((c) => ({ ...c })),
  };
}

/* -------------------------------------------------------------- fixtures -- */

interface DemoRecord {
  settlement: Settlement;
  /** Held apart from the settlement so it can never be serialised with it. */
  protectedPayment: TokenAmount;
}

function makeRecord(input: {
  id: string;
  reference: string;
  reached: StageId | null;
  state: Settlement["state"];
  bucket: Settlement["bucket"];
  quantity: number;
  price: string;
  reserved?: string;
  returned?: string;
  nextAction?: Settlement["nextAction"];
  expiresIn: number;
  checks?: ParticipantCheck[];
}): DemoRecord {
  return {
    protectedPayment: cash(input.price),
    settlement: {
      id: input.id,
      reference: input.reference,
      state: input.state,
      bucket: input.bucket,
      nextAction: input.nextAction,
      seller: SELLER,
      buyer: BUYER,
      assetSold: BOND,
      quantity: bonds(input.quantity),
      paymentAsset: CASH,
      // The plaintext is NOT here. Only the fact that it is protected.
      payment: { kind: "protected" },
      amountReserved: input.reserved ? cash(input.reserved) : undefined,
      amountReturned: input.returned ? cash(input.returned) : undefined,
      createdAt: DEMO_NOW - 7200,
      expiresAt: DEMO_NOW + input.expiresIn,
      participantChecks:
        input.checks ??
        ([
          { party: SELLER, status: "approved", jurisdiction: "GB" },
          { party: BUYER, status: "approved", jurisdiction: "GB" },
        ] as ParticipantCheck[]),
      stages: buildStages(input.reached),
      advanced: advanced(input.reference),
      source: "demo",
    },
  };
}

function seedRecords(): Map<string, DemoRecord> {
  const records: DemoRecord[] = [
    makeRecord({
      id: "s-2201",
      reference: "VEIL-2201",
      reached: "created",
      state: "waiting-for-other-party",
      bucket: "needs-action",
      quantity: 100,
      price: "95000000000",
      expiresIn: 3300,
      nextAction: {
        who: "you",
        label: "Confirm this settlement",
        description:
          "Review the terms and confirm. Your payment is reserved but not spent until the exchange happens.",
      },
    }),
    makeRecord({
      id: "s-2198",
      reference: "VEIL-2198",
      reached: "reserved",
      state: "ready-to-exchange",
      bucket: "in-progress",
      quantity: 250,
      price: "240000000000",
      reserved: "300000000000",
      expiresIn: 5400,
      nextAction: {
        who: "other-party",
        label: "Waiting for the other party",
        description: "The seller is completing their side. Nothing is required from you.",
      },
    }),
    makeRecord({
      id: "s-2187",
      reference: "VEIL-2187",
      reached: "closed",
      state: "closed",
      bucket: "completed",
      quantity: 100,
      price: "95000000000",
      reserved: "120000000000",
      returned: "25000000000",
      expiresIn: -3600,
    }),
    makeRecord({
      id: "s-2180",
      reference: "VEIL-2180",
      reached: "closed",
      state: "closed",
      bucket: "completed",
      quantity: 40,
      price: "38000000000",
      reserved: "50000000000",
      returned: "12000000000",
      expiresIn: -90000,
    }),
  ];
  return new Map(records.map((r) => [r.settlement.id, r]));
}

/* --------------------------------------------------------------- adapter -- */

const NEXT_STAGE: Record<string, StageId> = {
  confirm: "confirmed",
  reserve: "reserved",
  verify: "verified",
  exchange: "exchanged",
  return: "returned",
  close: "closed",
};

const STATE_AFTER: Record<StageId, Settlement["state"]> = {
  created: "waiting-for-other-party",
  confirmed: "ready-to-reserve",
  reserved: "ready-to-exchange",
  verified: "ready-to-exchange",
  exchanged: "completed",
  returned: "funds-returned",
  closed: "closed",
};

const BUCKET_AFTER: Record<StageId, Settlement["bucket"]> = {
  created: "needs-action",
  confirmed: "in-progress",
  reserved: "in-progress",
  verified: "in-progress",
  exchanged: "in-progress",
  returned: "in-progress",
  closed: "completed",
};

function fail(
  code: AdapterError["code"],
  message: string,
  detail?: string,
): Result<never> {
  return { ok: false, error: { code, message, detail } };
}

export class DemoAdapter implements VeilAdapter {
  readonly source = "demo" as const;

  private records = seedRecords();
  private counter = 2202;

  async network(): Promise<NetworkStatus> {
    return {
      label: "Demo",
      kind: "demo",
      connected: true,
      note: "Nothing here touches a blockchain. Figures mirror a real recorded settlement.",
      paused: false,
    };
  }

  async now(): Promise<number> {
    return DEMO_NOW;
  }

  async listAssets(): Promise<readonly Asset[]> {
    return [BOND, CASH];
  }

  async listSettlements(): Promise<readonly Settlement[]> {
    return [...this.records.values()].map((r) => r.settlement);
  }

  async getSettlement(id: string): Promise<Settlement | undefined> {
    return this.records.get(id)?.settlement;
  }

  async checkParticipants(input: {
    readonly assetMint: string;
    readonly parties: readonly string[];
  }): Promise<readonly ParticipantCheck[]> {
    if (input.assetMint !== BOND.mint) {
      return input.parties.map((address) => ({
        party: { address },
        status: "not-required" as const,
      }));
    }
    return input.parties.map((address) => {
      const known = address === SELLER.address || address === BUYER.address;
      // A deterministic, visible failure case: any address ending in "0" is
      // treated as unapproved so the eligibility-failure state can be shown.
      const unapproved = !known && address.trim().endsWith("0");
      return {
        party: {
          address,
          name:
            address === SELLER.address
              ? SELLER.name
              : address === BUYER.address
                ? BUYER.name
                : undefined,
        },
        status: unapproved ? ("not-approved" as const) : ("approved" as const),
        jurisdiction: unapproved ? undefined : "GB",
      };
    });
  }

  async createSettlement(draft: SettlementDraft): Promise<Result<{ id: string }>> {
    if (draft.otherParty.trim().length < 32) {
      return fail("validation", "Enter a valid wallet address for the other party.");
    }
    const quantity = Number(draft.quantity);
    if (!Number.isFinite(quantity) || quantity <= 0) {
      return fail("validation", "Enter a quantity greater than zero.");
    }

    this.counter += 1;
    const id = `s-${this.counter}`;
    const record = makeRecord({
      id,
      reference: `VEIL-${this.counter}`,
      reached: "created",
      state: "waiting-for-other-party",
      bucket: "needs-action",
      quantity,
      // The typed amount is converted by the caller; the demo stores a fixed
      // protected value rather than echoing user input into a fixture.
      price: "95000000000",
      expiresIn: Math.max(60, draft.expiresAt - DEMO_NOW),
      nextAction: {
        who: "other-party",
        label: "Waiting for the other party",
        description: "They need to confirm before funds can be reserved.",
      },
    });
    this.records.set(id, record);
    return { ok: true, value: { id } };
  }

  async revealPayment(id: string): Promise<Result<TokenAmount>> {
    const record = this.records.get(id);
    if (!record) return fail("validation", "That settlement could not be found.");
    return { ok: true, value: record.protectedPayment };
  }

  async advance(
    id: string,
    step: "confirm" | "reserve" | "verify" | "exchange" | "return" | "close",
  ): Promise<Result<Settlement>> {
    const record = this.records.get(id);
    if (!record) return fail("validation", "That settlement could not be found.");

    const stage = NEXT_STAGE[step];
    if (!stage) return fail("validation", "Unknown step.");

    const updated: Settlement = {
      ...record.settlement,
      state: STATE_AFTER[stage],
      bucket: BUCKET_AFTER[stage],
      stages: buildStages(stage),
      amountReserved:
        stage === "reserved" || record.settlement.amountReserved
          ? (record.settlement.amountReserved ?? cash("120000000000"))
          : undefined,
      amountReturned:
        stage === "returned" || stage === "closed"
          ? (record.settlement.amountReturned ?? cash("25000000000"))
          : record.settlement.amountReturned,
      nextAction:
        stage === "closed"
          ? {
              who: "nobody",
              label: "Complete",
              description: "Nothing further is required.",
            }
          : record.settlement.nextAction,
    };
    this.records.set(id, { ...record, settlement: updated });
    return { ok: true, value: updated };
  }

  async attemptUnderpayment(id: string): Promise<Result<never>> {
    const record = this.records.get(id);
    if (!record) return fail("validation", "That settlement could not be found.");
    return fail(
      "rejected-by-protocol",
      "Payment rejected: the protected amount did not match the agreed price. No assets moved.",
      "The program compares the payment against the amount fixed when the settlement was created. " +
        "In the recorded run this is rejected by name as AmountBindingCommitmentMismatch, with every balance unchanged.",
    );
  }
}
