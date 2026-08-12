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

/**
 * Where a value on screen came from. Every value carries one, and the UI shows
 * it — there is no unlabelled state.
 *
 * `public-cluster` is declared but not produced by any adapter yet. It exists so
 * that adding devnet later is a new adapter rather than a change to every
 * component that renders a source.
 */
export type DataSource = "demo" | "local-validator" | "public-cluster";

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

/* ======================================================================== */
/* Discovery                                                                */
/* ======================================================================== */
/*
 * Veil is not an exchange, an order book or a matching engine. Discovery is a
 * noticeboard: an institution says what it holds and would sell, or what it
 * wants to buy, and the two sides then agree terms privately. Nothing here
 * executes, and nothing here is a price.
 *
 * Discovery records are NOT on chain. The settlement programs have no discovery
 * model, so these live entirely in the adapter and are labelled accordingly.
 * Claiming otherwise would be the single most misleading thing this product
 * could do.
 */

export type InstrumentType =
  "government" | "supranational" | "corporate" | "covered" | "municipal";

export const INSTRUMENT_LABEL: Record<InstrumentType, string> = {
  government: "Government",
  supranational: "Supranational",
  corporate: "Corporate",
  covered: "Covered bond",
  municipal: "Municipal",
};

/** A bond that can be listed, requested or held. */
export interface Bond {
  readonly id: string;
  /** The on-chain mint, when one exists for this mock instrument. */
  readonly mint: string;
  readonly name: string;
  readonly issuer: string;
  /** A mock ISIN-shaped identifier. Not a real security identifier. */
  readonly identifier: string;
  readonly instrumentType: InstrumentType;
  readonly currency: string;
  /** Annual coupon as a percentage, e.g. 4.25. */
  readonly couponPercent: number;
  /** ISO date, e.g. "2035-06-07". */
  readonly maturity: string;
  readonly decimals: number;
  readonly symbol: string;
}

/** Whether the viewer may take part in a trade of this instrument. */
export type EligibilityState = "approved" | "not-approved" | "expired" | "pending";

export const ELIGIBILITY_LABEL: Record<EligibilityState, string> = {
  approved: "You are approved",
  "not-approved": "You are not approved",
  expired: "Your approval has expired",
  pending: "Approval pending",
};

/** An institution offering bonds it holds. */
export interface SellListing {
  readonly id: string;
  readonly kind: "sell";
  readonly bond: Bond;
  readonly seller: Party;
  /** Base units available in total. */
  readonly quantityAvailable: TokenAmount;
  /** Smallest parcel the seller will trade. */
  readonly minimumQuantity: TokenAmount;
  readonly yourEligibility: EligibilityState;
  /** Unix seconds. */
  readonly expiresAt: number;
  /**
   * Whether the seller has everything in place to settle immediately.
   * Deliberately not a price: payment terms are agreed privately.
   */
  readonly settlementReady: boolean;
  readonly paymentPreference: "protected" | "public";
  readonly source: DataSource;
  /** True when the signed-in institution owns this listing. */
  readonly isYours: boolean;
}

/** An institution asking for bonds it wants to buy. */
export interface BuyRequest {
  readonly id: string;
  readonly kind: "buy";
  /** A specific bond when known, otherwise the shape of what is wanted. */
  readonly bond?: Bond;
  readonly wantedIssuer: string;
  readonly instrumentType: InstrumentType;
  readonly currency: string;
  /** Inclusive ISO-date range the buyer will accept. */
  readonly maturityFrom: string;
  readonly maturityTo: string;
  readonly quantityWanted: TokenAmount;
  readonly buyer: Party;
  readonly yourEligibility: EligibilityState;
  readonly expiresAt: number;
  readonly paymentPreference: "protected" | "public";
  readonly source: DataSource;
  readonly isYours: boolean;
}

export type MarketListing = SellListing | BuyRequest;

export function isSellListing(listing: MarketListing): listing is SellListing {
  return listing.kind === "sell";
}

/** What the market page filters on. Every field is optional and additive. */
export interface MarketFilters {
  readonly side: "sell" | "buy";
  readonly query: string;
  readonly currency: string | "any";
  readonly instrumentType: InstrumentType | "any";
  readonly issuer: string | "any";
  readonly maturityFrom: string;
  readonly maturityTo: string;
  readonly couponMin: string;
  readonly couponMax: string;
  readonly quantityMin: string;
  readonly eligibleOnly: boolean;
  readonly expiringSoon: boolean;
}

export const EMPTY_MARKET_FILTERS: MarketFilters = {
  side: "sell",
  query: "",
  currency: "any",
  instrumentType: "any",
  issuer: "any",
  maturityFrom: "",
  maturityTo: "",
  couponMin: "",
  couponMax: "",
  quantityMin: "",
  eligibleOnly: false,
  expiringSoon: false,
};

/* ======================================================================== */
/* Global search                                                            */
/* ======================================================================== */

export type SearchResultKind = "bond" | "sell" | "buy" | "settlement" | "page";

export interface SearchResult {
  readonly id: string;
  readonly kind: SearchResultKind;
  readonly title: string;
  /** One line of context. NEVER a confidential amount. */
  readonly subtitle: string;
  readonly href: string;
  readonly source?: DataSource;
}

/* ======================================================================== */
/* Portfolio                                                                */
/* ======================================================================== */

/** How much of a holding is free to trade, and how much is committed. */
export interface BondHolding {
  readonly bond: Bond;
  /** Free to sell right now. */
  readonly available: TokenAmount;
  /** Committed to a settlement that has not completed. */
  readonly reserved: TokenAmount;
  /** Bought, but the exchange has not completed yet. */
  readonly pendingReceipt: TokenAmount;
  readonly yourEligibility: EligibilityState;
}

export interface CashPosition {
  readonly asset: Asset;
  readonly available: TokenAmount;
  readonly reserved: TokenAmount;
  /**
   * Held confidentially in a secure trade account. The plaintext is absent by
   * default and only obtainable through an explicit local reveal.
   */
  readonly protected: ProtectedAmount;
}

export interface PortfolioSummary {
  readonly holdings: readonly BondHolding[];
  readonly cash: readonly CashPosition[];
  readonly source: DataSource;
}

/* ======================================================================== */
/* Activity and actions                                                     */
/* ======================================================================== */

export type ActivityKind =
  | "settlement-created"
  | "terms-requested"
  | "buyer-confirmed"
  | "funds-reserved"
  | "payment-verified"
  | "exchange-completed"
  | "funds-returned"
  | "listing-created"
  | "request-created";

export interface SettlementActivity {
  readonly id: string;
  readonly kind: ActivityKind;
  /** Already plain language; components render it verbatim. */
  readonly title: string;
  readonly detail: string;
  readonly at: number;
  /** Where to go to act on or inspect this. Always a real route. */
  readonly href: string;
  readonly source: DataSource;
}

/** Something waiting on the signed-in institution. */
export interface UserAction {
  readonly id: string;
  readonly title: string;
  readonly description: string;
  /** Exactly one primary action per item. */
  readonly actionLabel: string;
  readonly href: string;
  readonly urgency: "normal" | "soon" | "urgent";
  readonly source: DataSource;
}

export interface DashboardSummary {
  readonly activeSettlements: number;
  readonly awaitingYou: number;
  readonly completedThisMonth: number;
  readonly bondsHeld: number;
}
