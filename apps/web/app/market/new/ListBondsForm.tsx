"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useState } from "react";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";
import type { Bond } from "@/lib/domain";

export function ListBondsForm({ bonds }: { readonly bonds: readonly Bond[] }) {
  const router = useRouter();
  const ids = { bond: useId(), qty: useId(), min: useId(), days: useId(), pay: useId() };

  const [bondId, setBondId] = useState(bonds[0]?.id ?? "");
  const [quantity, setQuantity] = useState("");
  const [minimum, setMinimum] = useState("");
  const [days, setDays] = useState("30");
  const [payment, setPayment] = useState<"protected" | "public">("protected");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (bonds.length === 0) {
    return (
      <Note tone="caution">
        No bonds are available to list from this data source. Switch to Demo to explore
        the workflow.
      </Note>
    );
  }

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);

    const result = await getAdapter().createSellListing({
      bondId,
      quantity,
      minimumQuantity: minimum || "1",
      expiryDays: days,
      paymentPreference: payment,
    });

    if (result.ok) {
      // Straight to the listing that was just created, so the user can see the
      // thing they made rather than a success message about it.
      router.push(`/market/sell/${result.value.id}`);
    } else {
      setError(result.error.message);
      setBusy(false);
    }
  }

  const selected = bonds.find((b) => b.id === bondId);

  return (
    <Card>
      <form className="stack-6" onSubmit={submit} noValidate>
        <div className="field">
          <label className="field__label" htmlFor={ids.bond}>
            Bond
          </label>
          <select
            id={ids.bond}
            className="field__control"
            value={bondId}
            onChange={(e) => setBondId(e.target.value)}
          >
            {bonds.map((b) => (
              <option key={b.id} value={b.id}>
                {b.name}
              </option>
            ))}
          </select>
          {selected ? (
            <span className="field__hint" style={{ marginTop: "var(--space-2)" }}>
              {selected.issuer} · {selected.couponPercent.toFixed(3)}% ·{" "}
              {selected.maturity} · {selected.currency}
            </span>
          ) : null}
        </div>

        <div className="form-grid">
          <div className="field">
            <label className="field__label" htmlFor={ids.qty}>
              Quantity available
            </label>
            <div className="field__suffix">
              <input
                id={ids.qty}
                className="field__control numeric"
                inputMode="numeric"
                placeholder="500"
                value={quantity}
                aria-invalid={Boolean(error)}
                onChange={(e) => {
                  setQuantity(e.target.value);
                  setError(null);
                }}
              />
              <span className="field__suffix-text">{selected?.symbol}</span>
            </div>
          </div>

          <div className="field">
            <label className="field__label" htmlFor={ids.min}>
              Minimum parcel
            </label>
            <div className="field__suffix">
              <input
                id={ids.min}
                className="field__control numeric"
                inputMode="numeric"
                placeholder="50"
                value={minimum}
                onChange={(e) => {
                  setMinimum(e.target.value);
                  setError(null);
                }}
              />
              <span className="field__suffix-text">{selected?.symbol}</span>
            </div>
          </div>
        </div>

        <div className="form-grid">
          <div className="field">
            <label className="field__label" htmlFor={ids.days}>
              Listing expires after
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

          <div className="field">
            <label className="field__label" htmlFor={ids.pay}>
              Payment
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
        </div>

        {error ? (
          <Note tone="critical" role="alert">
            {error}
          </Note>
        ) : null}

        <div className="form-actions">
          <Button type="submit" variant="primary" size="lg" busy={busy}>
            {busy ? "Listing…" : "List for sale"}
          </Button>
          <Link href="/market" className="btn btn--quiet">
            Cancel
          </Link>
        </div>
      </form>
    </Card>
  );
}
