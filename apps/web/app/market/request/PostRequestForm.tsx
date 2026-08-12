"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useState } from "react";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";
import { INSTRUMENT_LABEL, type InstrumentType } from "@/lib/domain";

export function PostRequestForm() {
  const router = useRouter();
  const ids = {
    issuer: useId(),
    type: useId(),
    ccy: useId(),
    from: useId(),
    to: useId(),
    qty: useId(),
    days: useId(),
    pay: useId(),
  };

  const [issuer, setIssuer] = useState("");
  const [instrumentType, setInstrumentType] = useState<InstrumentType>("government");
  const [currency, setCurrency] = useState("GBP");
  const [from, setFrom] = useState("2030-01-01");
  const [to, setTo] = useState("2036-12-31");
  const [quantity, setQuantity] = useState("");
  const [days, setDays] = useState("30");
  const [payment, setPayment] = useState<"protected" | "public">("protected");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);

    const result = await getAdapter().createBuyRequest({
      wantedIssuer: issuer,
      instrumentType,
      currency,
      maturityFrom: from,
      maturityTo: to,
      quantity,
      expiryDays: days,
      paymentPreference: payment,
    });

    if (result.ok) {
      router.push(`/market/buy/${result.value.id}`);
    } else {
      setError(result.error.message);
      setBusy(false);
    }
  }

  return (
    <Card>
      <form className="stack-6" onSubmit={submit} noValidate>
        <div className="field">
          <label className="field__label" htmlFor={ids.issuer}>
            Issuer or description
          </label>
          <span className="field__hint">
            A specific issuer, or the kind of bond you want.
          </span>
          <input
            id={ids.issuer}
            className="field__control"
            placeholder="HM Mock Treasury"
            value={issuer}
            aria-invalid={Boolean(error)}
            onChange={(e) => {
              setIssuer(e.target.value);
              setError(null);
            }}
          />
        </div>

        <div className="form-grid">
          <div className="field">
            <label className="field__label" htmlFor={ids.type}>
              Instrument type
            </label>
            <select
              id={ids.type}
              className="field__control"
              value={instrumentType}
              onChange={(e) => setInstrumentType(e.target.value as InstrumentType)}
            >
              {(Object.keys(INSTRUMENT_LABEL) as InstrumentType[]).map((t) => (
                <option key={t} value={t}>
                  {INSTRUMENT_LABEL[t]}
                </option>
              ))}
            </select>
          </div>

          <div className="field">
            <label className="field__label" htmlFor={ids.ccy}>
              Currency
            </label>
            <select
              id={ids.ccy}
              className="field__control"
              value={currency}
              onChange={(e) => setCurrency(e.target.value)}
            >
              <option value="GBP">GBP</option>
              <option value="EUR">EUR</option>
              <option value="USD">USD</option>
            </select>
          </div>
        </div>

        <div className="form-grid">
          <div className="field">
            <label className="field__label" htmlFor={ids.from}>
              Maturity from
            </label>
            <input
              id={ids.from}
              type="date"
              className="field__control"
              value={from}
              onChange={(e) => {
                setFrom(e.target.value);
                setError(null);
              }}
            />
          </div>
          <div className="field">
            <label className="field__label" htmlFor={ids.to}>
              Maturity to
            </label>
            <input
              id={ids.to}
              type="date"
              className="field__control"
              value={to}
              onChange={(e) => {
                setTo(e.target.value);
                setError(null);
              }}
            />
          </div>
        </div>

        <div className="form-grid">
          <div className="field">
            <label className="field__label" htmlFor={ids.qty}>
              Quantity wanted
            </label>
            <input
              id={ids.qty}
              className="field__control numeric"
              inputMode="numeric"
              placeholder="250"
              value={quantity}
              aria-invalid={Boolean(error)}
              onChange={(e) => {
                setQuantity(e.target.value);
                setError(null);
              }}
            />
          </div>

          <div className="field">
            <label className="field__label" htmlFor={ids.days}>
              Request expires after
            </label>
            <div className="field__suffix">
              <input
                id={ids.days}
                className="field__control numeric"
                inputMode="numeric"
                value={days}
                onChange={(e) => {
                  setDays(e.target.value);
                  setError(null);
                }}
              />
              <span className="field__suffix-text">days</span>
            </div>
          </div>
        </div>

        <div className="field">
          <label className="field__label" htmlFor={ids.pay}>
            Settlement preference
          </label>
          <select
            id={ids.pay}
            className="field__control"
            value={payment}
            onChange={(e) => setPayment(e.target.value as "protected" | "public")}
          >
            <option value="protected">Protected — the amount stays private</option>
            <option value="public">Public — the amount is visible</option>
          </select>
        </div>

        {error ? (
          <Note tone="critical" role="alert">
            {error}
          </Note>
        ) : null}

        <div className="form-actions">
          <Button type="submit" variant="primary" size="lg" busy={busy}>
            {busy ? "Posting…" : "Post request"}
          </Button>
          <Link href="/market?tab=buy" className="btn btn--quiet">
            Cancel
          </Link>
        </div>
      </form>
    </Card>
  );
}
