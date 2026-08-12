"use client";

import Link from "next/link";
import { useId, useState } from "react";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Note } from "@/components/ui/Note";
import { Stepper } from "@/components/ui/Stepper";
import { getAdapter } from "@/lib/adapter";
import type { Asset, ParticipantCheck } from "@/lib/domain";
import { parseAmount } from "@/lib/format";

const STEPS = [
  "Trade details",
  "Participant checks",
  "Review",
  "Sign and settle",
] as const;

interface Draft {
  assetSoldMint: string;
  quantity: string;
  otherParty: string;
  paymentAssetMint: string;
  /**
   * The confidential price.
   *
   * Component state only. It is never put in the URL, in storage, in a log, or
   * in any analytics call — see `docs/PRIVACY_MODEL.md`. It leaves the browser
   * exactly once, inside the commitment the settlement is created with.
   */
  paymentAmount: string;
  amountReserved: string;
  expiryHours: string;
}

type Errors = Partial<Record<keyof Draft, string>>;

const EMPTY: Draft = {
  assetSoldMint: "",
  quantity: "",
  otherParty: "",
  paymentAssetMint: "",
  paymentAmount: "",
  amountReserved: "",
  expiryHours: "24",
};

export function CreateSettlementFlow({ assets }: { readonly assets: readonly Asset[] }) {
  const soldAssets = assets.filter((a) => !a.supportsProtectedAmounts);
  const payAssets = assets.filter((a) => a.supportsProtectedAmounts);

  const [step, setStep] = useState(0);
  const [draft, setDraft] = useState<Draft>({
    ...EMPTY,
    assetSoldMint: soldAssets[0]?.mint ?? "",
    paymentAssetMint: payAssets[0]?.mint ?? "",
  });
  const [errors, setErrors] = useState<Errors>({});
  const [checks, setChecks] = useState<readonly ParticipantCheck[] | null>(null);
  const [checking, setChecking] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [createdId, setCreatedId] = useState<string | null>(null);

  const soldAsset = assets.find((a) => a.mint === draft.assetSoldMint);
  const payAsset = assets.find((a) => a.mint === draft.paymentAssetMint);

  function set<K extends keyof Draft>(key: K, value: Draft[K]) {
    setDraft((d) => ({ ...d, [key]: value }));
    setErrors((e) => ({ ...e, [key]: undefined }));
  }

  function validateDetails(): boolean {
    const next: Errors = {};
    if (!draft.assetSoldMint) next.assetSoldMint = "Choose the asset being sold.";
    if (!draft.paymentAssetMint) next.paymentAssetMint = "Choose the payment asset.";

    const qty = parseAmount(draft.quantity, soldAsset?.decimals ?? 0);
    if (!qty.ok) next.quantity = qty.reason;

    if (draft.otherParty.trim().length < 32) {
      next.otherParty = "Enter the other party's full wallet address.";
    }

    const price = parseAmount(draft.paymentAmount, payAsset?.decimals ?? 6);
    if (!price.ok) next.paymentAmount = price.reason;

    const reserved = parseAmount(draft.amountReserved, payAsset?.decimals ?? 6);
    if (!reserved.ok) next.amountReserved = reserved.reason;

    if (price.ok && reserved.ok && reserved.base < price.base) {
      next.amountReserved =
        "The public cash reserve must be at least the private agreed payment.";
    }

    const hours = Number(draft.expiryHours);
    if (!Number.isFinite(hours) || hours < 1 || hours > 168) {
      next.expiryHours = "Choose between 1 and 168 hours.";
    }

    setErrors(next);
    return Object.keys(next).length === 0;
  }

  async function goToChecks() {
    if (!validateDetails()) return;
    setStep(1);
    setChecking(true);
    const adapter = getAdapter();
    const result = await adapter.checkParticipants({
      assetMint: draft.assetSoldMint,
      parties: [draft.otherParty.trim()],
    });
    setChecks(result);
    setChecking(false);
  }

  async function submit() {
    // The guard that actually prevents a double submission: the handler exits
    // if one is already in flight, and the button is disabled while `busy`.
    if (submitting) return;
    setSubmitting(true);
    setSubmitError(null);

    const adapter = getAdapter();
    const hours = Number(draft.expiryHours);
    const now = await adapter.now();
    const result = await adapter.createSettlement({
      assetSoldMint: draft.assetSoldMint,
      quantity: draft.quantity,
      otherParty: draft.otherParty.trim(),
      paymentAssetMint: draft.paymentAssetMint,
      paymentAmount: draft.paymentAmount,
      amountReserved: draft.amountReserved,
      expiresAt: now + hours * 3600,
    });

    if (result.ok) {
      setCreatedId(result.value.id);
      setStep(3);
    } else {
      setSubmitError(result.error.message);
    }
    setSubmitting(false);
  }

  const blockedParty = checks?.find((c) => c.status === "not-approved");

  return (
    <div className="stack-6">
      <Stepper steps={[...STEPS]} current={step} />

      {step === 0 ? (
        <DetailsStep
          draft={draft}
          errors={errors}
          soldAssets={soldAssets}
          payAssets={payAssets}
          payAsset={payAsset}
          soldAsset={soldAsset}
          onChange={set}
          onNext={goToChecks}
        />
      ) : null}

      {step === 1 ? (
        <ChecksStep
          checking={checking}
          checks={checks}
          blocked={Boolean(blockedParty)}
          onBack={() => setStep(0)}
          onNext={() => setStep(2)}
        />
      ) : null}

      {step === 2 ? (
        <ReviewStep
          draft={draft}
          soldAsset={soldAsset}
          payAsset={payAsset}
          submitting={submitting}
          error={submitError}
          onBack={() => setStep(1)}
          onSubmit={submit}
        />
      ) : null}

      {step === 3 && createdId ? <DoneStep id={createdId} /> : null}
    </div>
  );
}

/* ------------------------------------------------------------ step one -- */

function DetailsStep({
  draft,
  errors,
  soldAssets,
  payAssets,
  soldAsset,
  payAsset,
  onChange,
  onNext,
}: {
  draft: Draft;
  errors: Errors;
  soldAssets: readonly Asset[];
  payAssets: readonly Asset[];
  soldAsset: Asset | undefined;
  payAsset: Asset | undefined;
  onChange: <K extends keyof Draft>(key: K, value: Draft[K]) => void;
  onNext: () => void;
}) {
  const ids = {
    asset: useId(),
    quantity: useId(),
    party: useId(),
    payAsset: useId(),
    price: useId(),
    reserved: useId(),
    expiry: useId(),
  };

  return (
    <Card>
      <form
        className="stack-6"
        onSubmit={(e) => {
          e.preventDefault();
          onNext();
        }}
        noValidate
      >
        <div className="stack">
          <h2 className="heading">What are you selling?</h2>
          <p className="body-secondary">
            The asset moves to the other party only when their payment is verified.
          </p>
        </div>

        <div className="form-grid">
          <Field id={ids.asset} label="Asset being sold" error={errors.assetSoldMint}>
            <select
              id={ids.asset}
              className="field__control"
              value={draft.assetSoldMint}
              onChange={(e) => onChange("assetSoldMint", e.target.value)}
            >
              {soldAssets.map((a) => (
                <option key={a.mint} value={a.mint}>
                  {a.name}
                </option>
              ))}
            </select>
          </Field>

          <Field id={ids.quantity} label="Quantity" error={errors.quantity}>
            <div className="field__suffix">
              <input
                id={ids.quantity}
                className="field__control numeric"
                inputMode="decimal"
                placeholder="100"
                value={draft.quantity}
                aria-invalid={Boolean(errors.quantity)}
                onChange={(e) => onChange("quantity", e.target.value)}
              />
              <span className="field__suffix-text">{soldAsset?.symbol}</span>
            </div>
          </Field>
        </div>

        <Field
          id={ids.party}
          label="Other party"
          error={errors.otherParty}
          hint="The wallet address that will receive the asset and make the payment."
        >
          <input
            id={ids.party}
            className="field__control mono"
            placeholder="Wallet address"
            autoComplete="off"
            spellCheck={false}
            value={draft.otherParty}
            aria-invalid={Boolean(errors.otherParty)}
            onChange={(e) => onChange("otherParty", e.target.value)}
          />
        </Field>

        <hr style={{ border: "none", borderTop: "1px solid var(--line)", margin: 0 }} />

        <div className="stack">
          <h2 className="heading">How will you be paid?</h2>
        </div>

        <Field id={ids.payAsset} label="Payment asset" error={errors.paymentAssetMint}>
          <select
            id={ids.payAsset}
            className="field__control"
            value={draft.paymentAssetMint}
            onChange={(e) => onChange("paymentAssetMint", e.target.value)}
          >
            {payAssets.map((a) => (
              <option key={a.mint} value={a.mint}>
                {a.name}
              </option>
            ))}
          </select>
        </Field>

        <Note tone="info">
          <strong>These are not two prices.</strong> The private agreed payment is what
          the seller receives. The public cash reserve is the visible cash envelope locked
          for the trade. Anything above the payment returns to the buyer. Keeping the
          reserve above the payment helps avoid revealing the private price.
        </Note>

        <div className="form-grid">
          <Field
            id={ids.price}
            label="Private agreed payment"
            error={errors.paymentAmount}
            hint="What the seller receives. Only the two parties can see it."
          >
            <div className="field__suffix">
              <input
                id={ids.price}
                className="field__control numeric"
                inputMode="decimal"
                placeholder="95000.00"
                autoComplete="off"
                // Never autofilled, never remembered by the browser.
                data-1p-ignore="true"
                value={draft.paymentAmount}
                aria-invalid={Boolean(errors.paymentAmount)}
                onChange={(e) => onChange("paymentAmount", e.target.value)}
              />
              <span className="field__suffix-text">{payAsset?.symbol}</span>
            </div>
          </Field>

          <Field
            id={ids.reserved}
            label="Public cash reserve"
            error={errors.amountReserved}
            hint="The visible cash envelope. Anything unused returns to the buyer."
          >
            <div className="field__suffix">
              <input
                id={ids.reserved}
                className="field__control numeric"
                inputMode="decimal"
                placeholder="120000.00"
                autoComplete="off"
                value={draft.amountReserved}
                aria-invalid={Boolean(errors.amountReserved)}
                onChange={(e) => onChange("amountReserved", e.target.value)}
              />
              <span className="field__suffix-text">{payAsset?.symbol}</span>
            </div>
          </Field>
        </div>

        <Field
          id={ids.expiry}
          label="Expires after"
          error={errors.expiryHours}
          hint="If nothing happens by then, everything returns to where it started."
        >
          <div className="field__suffix">
            <input
              id={ids.expiry}
              className="field__control numeric"
              inputMode="numeric"
              value={draft.expiryHours}
              aria-invalid={Boolean(errors.expiryHours)}
              onChange={(e) => onChange("expiryHours", e.target.value)}
            />
            <span className="field__suffix-text">hours</span>
          </div>
        </Field>

        <div className="form-actions">
          <Button type="submit" variant="primary" size="lg">
            Continue
          </Button>
          <Link href="/" className="btn btn--quiet">
            Cancel
          </Link>
        </div>
      </form>
    </Card>
  );
}

function Field({
  id,
  label,
  hint,
  error,
  children,
}: {
  id: string;
  label: string;
  hint?: string;
  error?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="field">
      <label className="field__label" htmlFor={id}>
        {label}
      </label>
      {hint ? <span className="field__hint">{hint}</span> : null}
      {children}
      {error ? (
        <span className="field__error" role="alert">
          {error}
        </span>
      ) : null}
    </div>
  );
}

/* ------------------------------------------------------------ step two -- */

function ChecksStep({
  checking,
  checks,
  blocked,
  onBack,
  onNext,
}: {
  checking: boolean;
  checks: readonly ParticipantCheck[] | null;
  blocked: boolean;
  onBack: () => void;
  onNext: () => void;
}) {
  return (
    <Card>
      <div className="stack-6">
        <div className="stack">
          <h2 className="heading">Participant checks</h2>
          <p className="body-secondary">
            Only approved participants can receive this asset. The check runs on the asset
            itself, so it cannot be skipped.
          </p>
        </div>

        {checking ? (
          <div aria-live="polite">
            <div className="skeleton" style={{ height: "3.5rem" }} />
            <p className="meta" style={{ marginTop: "var(--space-3)" }}>
              Checking…
            </p>
          </div>
        ) : (
          <div aria-live="polite">
            {(checks ?? []).map((check) => (
              <div className="check" key={check.party.address}>
                <span className="check__icon" aria-hidden="true">
                  {check.status === "approved"
                    ? "✓"
                    : check.status === "not-required"
                      ? "–"
                      : "✕"}
                </span>
                <div className="check__main">
                  <p className="check__title">{check.party.name ?? "Other party"}</p>
                  <p className="address">{check.party.address}</p>
                </div>
                <Badge
                  tone={
                    check.status === "approved"
                      ? "positive"
                      : check.status === "not-required"
                        ? "neutral"
                        : "critical"
                  }
                >
                  {check.status === "approved"
                    ? "Approved"
                    : check.status === "not-required"
                      ? "Not required"
                      : check.status === "expired"
                        ? "Approval expired"
                        : "Not approved"}
                </Badge>
              </div>
            ))}
          </div>
        )}

        {blocked ? (
          <Note tone="critical" role="alert">
            <strong>This party cannot receive the asset.</strong> They have not been
            approved for it. Ask your administrator to approve them, or use a different
            address.
          </Note>
        ) : null}

        <div className="form-actions">
          <Button
            variant="primary"
            size="lg"
            onClick={onNext}
            disabled={checking || blocked}
          >
            Continue
          </Button>
          <Button variant="quiet" onClick={onBack}>
            Back
          </Button>
        </div>
      </div>
    </Card>
  );
}

/* ---------------------------------------------------------- step three -- */

function ReviewStep({
  draft,
  soldAsset,
  payAsset,
  submitting,
  error,
  onBack,
  onSubmit,
}: {
  draft: Draft;
  soldAsset: Asset | undefined;
  payAsset: Asset | undefined;
  submitting: boolean;
  error: string | null;
  onBack: () => void;
  onSubmit: () => void;
}) {
  const [showAmount, setShowAmount] = useState(false);

  return (
    <Card>
      <div className="stack-6">
        <div className="stack">
          <h2 className="heading">Review</h2>
          <p className="body-secondary">
            Check these terms carefully. Once both sides agree they cannot be changed.
          </p>
        </div>

        <dl className="datalist">
          <Row label="Asset being sold">
            {draft.quantity} {soldAsset?.symbol}
            <span className="meta"> · {soldAsset?.name}</span>
          </Row>
          <Row label="Other party">
            <span className="address">{draft.otherParty}</span>
          </Row>
          <Row label="Private agreed payment">
            <span className="protected">
              {showAmount ? (
                <span className="protected__value numeric">
                  {draft.paymentAmount} {payAsset?.symbol}
                </span>
              ) : (
                <span className="protected__mask" aria-hidden="true">
                  ••••••
                </span>
              )}
              <Button variant="quiet" onClick={() => setShowAmount((v) => !v)}>
                {showAmount ? "Hide" : "Show"}
              </Button>
            </span>
          </Row>
          <Row label="Public cash reserve">
            <span className="numeric">
              {draft.amountReserved} {payAsset?.symbol}
            </span>
            <span className="meta"> · anything unused is returned to the buyer</span>
          </Row>
          <Row label="Expires after">{draft.expiryHours} hours</Row>
        </dl>

        <Note tone="info">
          Nothing moves until both sides have committed. If the other party never
          confirms, the settlement expires and your asset returns to you.
        </Note>

        {error ? (
          <Note tone="critical" role="alert">
            {error}
          </Note>
        ) : null}

        <div className="form-actions">
          <Button variant="primary" size="lg" onClick={onSubmit} busy={submitting}>
            {submitting ? "Creating…" : "Create settlement"}
          </Button>
          <Button variant="quiet" onClick={onBack} disabled={submitting}>
            Back
          </Button>
        </div>
      </div>
    </Card>
  );
}

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="datalist__row">
      <dt className="datalist__key">{label}</dt>
      <dd className="datalist__value">{children}</dd>
    </div>
  );
}

/* ----------------------------------------------------------- step four -- */

function DoneStep({ id }: { readonly id: string }) {
  return (
    <Card variant="accent">
      <div className="stack-5">
        <div className="stack">
          <h2 className="heading">Demo settlement created</h2>
          <p>
            The simulated asset is reserved and the other party is ready to confirm. No
            wallet was connected and no Solana transaction was sent.
          </p>
        </div>
        <div className="form-actions">
          <Link href={`/settlements/${id}`} className="btn btn--primary btn--lg">
            View settlement
          </Link>
          <Link href="/" className="btn btn--secondary">
            Back to overview
          </Link>
        </div>
      </div>
    </Card>
  );
}
