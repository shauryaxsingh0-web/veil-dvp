"use client";

import Link from "next/link";
import { useId, useState } from "react";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";

/** Offer to sell into a buy request. Quantity only — payment stays private. */
export function RespondForm({
  requestId,
  symbol,
  wanted,
}: {
  readonly requestId: string;
  readonly symbol: string;
  readonly wanted: string;
}) {
  const fieldId = useId();
  const [quantity, setQuantity] = useState(wanted);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [sent, setSent] = useState(false);

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    const result = await getAdapter().respondToRequest(requestId, quantity);
    if (result.ok) setSent(true);
    else setError(result.error.message);
    setBusy(false);
  }

  if (sent) {
    return (
      <Card variant="accent">
        <div className="stack-5">
          <div className="stack">
            <h2 className="heading">Offer sent</h2>
            <p>
              You offered {quantity} {symbol}. Agree the payment privately, then create
              the settlement to exchange.
            </p>
          </div>
          <div className="form-actions">
            <Link href="/settlements/new" className="btn btn--primary btn--lg">
              Create settlement
            </Link>
            <Link href="/market?tab=buy" className="btn btn--secondary">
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
          <h2 className="heading">Respond with an offer</h2>
          <p className="body-secondary">
            Say how much you can supply. Payment is agreed privately between the two of
            you.
          </p>
        </div>

        <div className="field">
          <label className="field__label" htmlFor={fieldId}>
            Quantity you can supply
          </label>
          <span className="field__hint">They asked for {wanted}.</span>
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
          An offer commits you to nothing. It opens a private conversation.
        </Note>

        <div className="form-actions">
          <Button type="submit" variant="primary" size="lg" busy={busy}>
            {busy ? "Sending…" : "Respond with an offer"}
          </Button>
          <Link href="/market?tab=buy" className="btn btn--quiet">
            Back to market
          </Link>
        </div>
      </form>
    </Card>
  );
}
