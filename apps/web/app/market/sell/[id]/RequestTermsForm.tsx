"use client";

import Link from "next/link";
import { useId, useState } from "react";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";

/**
 * Ask the seller to open a private negotiation.
 *
 * This deliberately collects a quantity and nothing else. The payment is agreed
 * between the two parties off the record; asking for it here would put a number
 * on a screen that the whole design exists to keep private.
 */
export function RequestTermsForm({
  listingId,
  symbol,
  minimum,
  available,
}: {
  readonly listingId: string;
  readonly symbol: string;
  readonly minimum: string;
  readonly available: string;
}) {
  const fieldId = useId();
  const [quantity, setQuantity] = useState(minimum);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [sent, setSent] = useState(false);

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);

    const result = await getAdapter().requestTerms(listingId, quantity);
    if (result.ok) setSent(true);
    else setError(result.error.message);
    setBusy(false);
  }

  if (sent) {
    return (
      <Card variant="accent">
        <div className="stack-5">
          <div className="stack">
            <h2 className="heading">Request sent</h2>
            <p>
              The seller has been asked for terms on {quantity} {symbol}. Agree the
              payment privately, then create the settlement.
            </p>
          </div>
          <div className="form-actions">
            <Link href="/settlements/new" className="btn btn--primary btn--lg">
              Create settlement
            </Link>
            <Link href="/market" className="btn btn--secondary">
              Back to market
            </Link>
          </div>
        </div>
      </Card>
    );
  }

  return (
    <Card>
      <form className="stack-5" onSubmit={submit} noValidate>
        <div className="stack">
          <h2 className="heading">Request terms</h2>
          <p className="body-secondary">
            Tell the seller how much you want. Payment is agreed privately between the two
            of you — nothing about it is published.
          </p>
        </div>

        <div className="field">
          <label className="field__label" htmlFor={fieldId}>
            Quantity
          </label>
          <span className="field__hint">
            Between {minimum} and {available} {symbol}.
          </span>
          <div className="field__suffix">
            <input
              id={fieldId}
              className="field__control numeric"
              inputMode="numeric"
              value={quantity}
              aria-invalid={Boolean(error)}
              onChange={(e) => {
                setQuantity(e.target.value);
                setError(null);
              }}
            />
            <span className="field__suffix-text">{symbol}</span>
          </div>
          {error ? (
            <span className="field__error" role="alert">
              {error}
            </span>
          ) : null}
        </div>

        <Note tone="info">
          Requesting terms commits you to nothing. It opens a private conversation; either
          side can walk away.
        </Note>

        <div className="form-actions">
          <Button type="submit" variant="primary" size="lg" busy={busy}>
            {busy ? "Sending…" : "Request terms"}
          </Button>
          <Link href="/market" className="btn btn--quiet">
            Back to market
          </Link>
        </div>
      </form>
    </Card>
  );
}
