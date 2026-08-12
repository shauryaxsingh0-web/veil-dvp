/**
 * Veil DvP — typed domain models.
 *
 * These mirror the on-chain state in `programs/veil-settlement/src/state/` but
 * are named for the person using the product, not for the protocol. A user does
 * not have a "quote with a confidential cash leg"; they have a settlement whose
 * payment amount is protected.
 *
 * The mapping is documented on each type so the two vocabularies can be checked
 * against each other rather than guessed at.
 */

/** Where a value on screen came from. There is no unlabelled third option. */
export type DataSource = "demo" | "localnet";

/**
 * A token amount in base units, with the decimals needed to render it.
 *
 * Never a `number`. Base units are `u64` on chain and JavaScript's `number`
 * loses integer precision above 2^53 — which is reachable for a six-decimal
 * cash token at 9,007,199,254 units. `bigint` all the way to the formatter.
 */
export interface TokenAmount {
  readonly base: bigint;
  readonly decimals: number;
  readonly symbol: string;
}

/**
 * A payment amount the protocol keeps confidential.
 *
 * The plaintext is **absent by default**. It is only ever populated in memory,
 * for the local user who holds the decryption key, after they explicitly ask to
 * see it. It is never placed in a URL, a log, analytics, browser storage, or
 * any adapter payload that could be persisted — see `docs/PRIVACY_MODEL.md`.
 */
export interface ProtectedAmount {
  /** Discriminant, so a protected amount can never be mistaken for a plain one. */
  readonly kind: "protected";
  /**
   * Present only after a deliberate local reveal by the key holder.
   * `undefined` means "this viewer cannot see it", not "it is zero".
   */
  readonly revealed?: TokenAmount;
}

export function isRevealed(
  amount: ProtectedAmount,
): amount is ProtectedAmount & { revealed: TokenAmount } {
  return amount.revealed !== undefined;
}

/** An asset that can be exchanged. `bond` is delivered; `cash` pays for it. */
export interface Asset {
  readonly mint: string;
  readonly symbol: string;
  readonly name: string;
  readonly decimals: number;
  /** Whether transfers of this asset run the participant checks. */
  readonly participantChecks: boolean;
  /** Whether payment amounts in this asset can be protected. */
  readonly supportsProtectedAmounts: boolean;
}

/** A wallet taking part in a settlement. */
export interface Party {
  readonly address: string;
  /** A human label when one is known. Never invented — falls back to the address. */
  readonly name?: string;
}

/**
 * Whether a party is allowed to hold the asset.
 *
 * Plain language for what the eligibility hook's `Participant` record says.
 */
export interface ParticipantCheck {
  readonly party: Party;
  readonly status: "approved" | "not-approved" | "expired" | "not-required";
  /** Jurisdiction code recorded at approval, e.g. `GB`. */
  readonly jurisdiction?: string;
  /** Unix seconds. Absent means no expiry was set. */
  readonly approvalExpiry?: number;
}

/**
 * The seven steps of the visible product journey.
 *
 * These map onto protocol instructions, but a user is never shown that mapping
 * unless they open Advanced details:
 *
 *   created   -> create_quote_confidential
 *   confirmed -> accept_quote
 *   reserved  -> prepare_confidential_escrow
 *   verified  -> the four proof contexts being verified
 *   exchanged -> settle_confidential
 *   returned  -> withdraw_confidential_escrow
 *   closed    -> reclaim_escrow x2 + close_quote
 */
export type StageId =
  "created" | "confirmed" | "reserved" | "verified" | "exchanged" | "returned" | "closed";

export const STAGE_ORDER: readonly StageId[] = [
  "created",
  "confirmed",
  "reserved",
  "verified",
  "exchanged",
  "returned",
  "closed",
] as const;

export type StageState = "pending" | "active" | "done" | "failed";

export interface Stage {
  readonly id: StageId;
  /** Plain-language title. No protocol vocabulary. */
  readonly title: string;
  /** One sentence explaining what happened, or what will. */
  readonly note: string;
  readonly state: StageState;
  /** Does this step happen on Solana, or before it? */
  readonly where: "off-chain" | "on-chain";
  /** Is what this step moves visible to everyone, or protected? */
  readonly visibility: "public" | "protected";
  /** Unix seconds, when it has happened. */
  readonly at?: number;
  /** Present only for a step that produced a real, confirmed transaction. */
  readonly signature?: string;
}

/** Plain-language status shown as the headline of a settlement. */
export type SettlementState =
  | "waiting-for-other-party"
  | "ready-to-reserve"
  | "ready-to-exchange"
  | "completed"
  | "funds-returned"
  | "closed"
  | "expired"
  | "cancelled";

/** Which of the three home categories a settlement belongs in. */
export type Bucket = "needs-action" | "in-progress" | "completed";

export interface Settlement {
  readonly id: string;
  readonly reference: string;
  readonly state: SettlementState;
  readonly bucket: Bucket;
  /** Whose turn it is, in plain language. Empty when nothing is required. */
  readonly nextAction?: {
    readonly who: "you" | "other-party" | "nobody";
    readonly label: string;
    readonly description: string;
  };

  readonly seller: Party;
  readonly buyer: Party;

  readonly assetSold: Asset;
  readonly quantity: TokenAmount;

  readonly paymentAsset: Asset;
  /** The agreed price. Protected: absent unless deliberately revealed. */
  readonly payment: ProtectedAmount;
  /** Public by construction — the reserved envelope, not the price. */
  readonly amountReserved?: TokenAmount;
  /** Public once returned — the unused part of the reservation. */
  readonly amountReturned?: TokenAmount;

  readonly createdAt: number;
  readonly expiresAt: number;

  readonly participantChecks: readonly ParticipantCheck[];
  readonly stages: readonly Stage[];

  /** Everything technical, for the collapsed Advanced details panel. */
  readonly advanced: AdvancedDetails;

  readonly source: DataSource;
}

/**
 * The technical evidence. Never shown by default; never needed to operate the
 * product. Present so a reviewer can check the claims rather than trust them.
 */
export interface AdvancedDetails {
  readonly settlementProgramId: string;
  readonly participantProgramId: string;
  /** `terms_hash`, presented as "trade fingerprint". */
  readonly tradeFingerprint: string;
  readonly accounts: {
    readonly settlementRecord: string;
    readonly secureAssetAccount: string;
    readonly securePaymentAccount: string;
  };
  readonly privacyVerifications: readonly PrivacyVerification[];
  /** Confirmed signatures only. An empty list means none happened. */
  readonly transactions: readonly TransactionRecord[];
  readonly rent?: {
    readonly fundedLamports: number;
    readonly recoveredLamports: number;
  };
  readonly securityChecks: readonly SecurityCheck[];
}

/** A ZK proof context, in plain language. */
export interface PrivacyVerification {
  readonly id: string;
  /** What this verification establishes, for a non-specialist. */
  readonly purpose: string;
  readonly status: "verified" | "pending" | "closed";
  /** Protocol name, shown only inside Advanced details. */
  readonly technicalName: string;
}

export interface TransactionRecord {
  readonly step: string;
  readonly signature: string;
  readonly computeUnits?: number;
  readonly sizeBytes?: number;
}

export interface SecurityCheck {
  readonly id: string;
  /** Plain-language claim, e.g. "Both sides exchange together". */
  readonly claim: string;
  readonly passed: boolean;
  /** The invariant this corresponds to, for Advanced details. */
  readonly invariant?: string;
}

/* ------------------------------------------------------------------ input -- */

/** What the guided Create settlement flow collects. */
export interface SettlementDraft {
  readonly assetSoldMint: string;
  readonly quantity: string;
  readonly otherParty: string;
  readonly paymentAssetMint: string;
  /**
   * The confidential price, as the user typed it.
   *
   * Held in component state only. It is never written to a URL, to storage, or
   * to any log, and it leaves the browser exactly once — inside the commitment
   * the settlement is created with.
   */
  readonly paymentAmount: string;
  readonly amountReserved: string;
  /** Unix seconds. */
  readonly expiresAt: number;
}

export interface FieldError {
  readonly field: keyof SettlementDraft;
  readonly message: string;
}
