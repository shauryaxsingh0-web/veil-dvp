"use client";

import Link from "next/link";
import { useMemo, useState } from "react";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { applyBuyFilters, applySellFilters } from "@/lib/adapter/demo";
import {
  EMPTY_MARKET_FILTERS,
  INSTRUMENT_LABEL,
  type BuyRequest,
  type InstrumentType,
  type MarketFilters,
  type SellListing,
} from "@/lib/domain";
import { formatRelative, partyLabel } from "@/lib/format";

/**
 * The market: two tabs, one filter set, no prices.
 *
 * A listing deliberately shows no price. Payment terms are agreed privately
 * between the two parties — publishing an indicative number here would
 * contradict the entire point of a protected payment.
 */
export function MarketView({
  listings,
  requests,
  now,
  initialQuery,
  initialTab,
}: {
  readonly listings: readonly SellListing[];
  readonly requests: readonly BuyRequest[];
  readonly now: number;
  readonly initialQuery: string;
  readonly initialTab?: string;
}) {
  const [filters, setFilters] = useState<MarketFilters>({
    ...EMPTY_MARKET_FILTERS,
    side: initialTab === "buy" ? "buy" : "sell",
    query: initialQuery,
  });
  const [sheetOpen, setSheetOpen] = useState(false);

  const issuers = useMemo(() => {
    const set = new Set<string>();
    listings.forEach((l) => set.add(l.bond.issuer));
    requests.forEach((r) => set.add(r.wantedIssuer));
    return [...set].sort();
  }, [listings, requests]);

  const currencies = useMemo(() => {
    const set = new Set<string>();
    listings.forEach((l) => set.add(l.bond.currency));
    requests.forEach((r) => set.add(r.currency));
    return [...set].sort();
  }, [listings, requests]);

  const visibleListings = useMemo(
    () => applySellFilters(listings, filters),
    [listings, filters],
  );
  const visibleRequests = useMemo(
    () => applyBuyFilters(requests, filters),
    [requests, filters],
  );

  function set<K extends keyof MarketFilters>(key: K, value: MarketFilters[K]) {
    setFilters((f) => ({ ...f, [key]: value }));
  }

  function reset() {
    setFilters({ ...EMPTY_MARKET_FILTERS, side: filters.side });
  }

  const filtersActive = useMemo(() => {
    const { side: _side, ...rest } = filters;
    const { side: _s2, ...defaults } = EMPTY_MARKET_FILTERS;
    return JSON.stringify(rest) !== JSON.stringify(defaults);
  }, [filters]);

  const showing =
    filters.side === "sell" ? visibleListings.length : visibleRequests.length;
  const total = filters.side === "sell" ? listings.length : requests.length;

  const filterControls = (
    <>
      <div className="filters">
        <Field label="Search" id="market-q">
          <input
            id="market-q"
            type="search"
            className="field__control"
            placeholder="Bond, issuer or identifier"
            value={filters.query}
            onChange={(e) => set("query", e.target.value)}
          />
        </Field>
        <Field label="Currency" id="market-ccy">
          <select
            id="market-ccy"
            className="field__control"
            value={filters.currency}
            onChange={(e) => set("currency", e.target.value)}
          >
            <option value="any">Any currency</option>
            {currencies.map((c) => (
              <option key={c} value={c}>
                {c}
              </option>
            ))}
          </select>
        </Field>
        <Field label="Instrument type" id="market-type">
          <select
            id="market-type"
            className="field__control"
            value={filters.instrumentType}
            onChange={(e) =>
              set("instrumentType", e.target.value as InstrumentType | "any")
            }
          >
            <option value="any">Any type</option>
            {(Object.keys(INSTRUMENT_LABEL) as InstrumentType[]).map((t) => (
              <option key={t} value={t}>
                {INSTRUMENT_LABEL[t]}
              </option>
            ))}
          </select>
        </Field>
        <Field label="Issuer" id="market-issuer">
          <select
            id="market-issuer"
            className="field__control"
            value={filters.issuer}
            onChange={(e) => set("issuer", e.target.value)}
          >
            <option value="any">Any issuer</option>
            {issuers.map((i) => (
              <option key={i} value={i}>
                {i}
              </option>
            ))}
          </select>
        </Field>
        <Field label="Maturity from" id="market-mat-from">
          <input
            id="market-mat-from"
            type="date"
            className="field__control"
            value={filters.maturityFrom}
            onChange={(e) => set("maturityFrom", e.target.value)}
          />
        </Field>
        <Field label="Maturity to" id="market-mat-to">
          <input
            id="market-mat-to"
            type="date"
            className="field__control"
            value={filters.maturityTo}
            onChange={(e) => set("maturityTo", e.target.value)}
          />
        </Field>
        {filters.side === "sell" ? (
          <>
            <Field label="Coupon at least" id="market-coupon-min">
              <input
                id="market-coupon-min"
                inputMode="decimal"
                className="field__control numeric"
                placeholder="0.00"
                value={filters.couponMin}
                onChange={(e) => set("couponMin", e.target.value)}
              />
            </Field>
            <Field label="Coupon at most" id="market-coupon-max">
              <input
                id="market-coupon-max"
                inputMode="decimal"
                className="field__control numeric"
                placeholder="10.00"
                value={filters.couponMax}
                onChange={(e) => set("couponMax", e.target.value)}
              />
            </Field>
          </>
        ) : null}
        <Field label="Quantity at least" id="market-qty">
          <input
            id="market-qty"
            inputMode="numeric"
            className="field__control numeric"
            placeholder="0"
            value={filters.quantityMin}
            onChange={(e) => set("quantityMin", e.target.value)}
          />
        </Field>
      </div>

      <div className="filters__toggles" style={{ marginTop: "var(--space-4)" }}>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={filters.eligibleOnly}
            onChange={(e) => set("eligibleOnly", e.target.checked)}
          />
          Only what I can trade
        </label>
        <label className="checkbox">
          <input
            type="checkbox"
            checked={filters.expiringSoon}
            onChange={(e) => set("expiringSoon", e.target.checked)}
          />
          Expiring within a week
        </label>
        {filtersActive ? (
          <Button variant="quiet" onClick={reset}>
            Reset filters
          </Button>
        ) : null}
      </div>
    </>
  );

  return (
    <div className="stack-5">
      <div className="tabs" role="tablist" aria-label="Market side">
        <button
          type="button"
          role="tab"
          className="tabs__tab"
          aria-selected={filters.side === "sell"}
          onClick={() => set("side", "sell")}
        >
          Bonds for sale<span className="tabs__count">{listings.length}</span>
        </button>
        <button
          type="button"
          role="tab"
          className="tabs__tab"
          aria-selected={filters.side === "buy"}
          onClick={() => set("side", "buy")}
        >
          Requests to buy<span className="tabs__count">{requests.length}</span>
        </button>
      </div>

      {/* Filters inline on a large screen, in a sheet on a small one. */}
      <div className="filters-desktop">
        <Card>{filterControls}</Card>
      </div>
      <div className="filters-mobile">
        <Button variant="secondary" full onClick={() => setSheetOpen(true)}>
          Filters{filtersActive ? " · active" : ""}
        </Button>
      </div>

      {sheetOpen ? (
        <FilterSheet onClose={() => setSheetOpen(false)}>{filterControls}</FilterSheet>
      ) : null}

      {showing === 0 ? (
        <Card>
          <EmptyState
            title="Nothing matches"
            action={
              filtersActive ? (
                <Button variant="secondary" onClick={reset}>
                  Reset filters
                </Button>
              ) : (
                <Link
                  href={filters.side === "sell" ? "/market/new" : "/market/request"}
                  className="btn btn--primary"
                >
                  {filters.side === "sell"
                    ? "List bonds for sale"
                    : "Post request to buy"}
                </Link>
              )
            }
          >
            {filtersActive
              ? "No opportunity matches these filters. Widen the maturity range or clear the filters."
              : "Nothing is being offered here yet. You could be the first."}
          </EmptyState>
        </Card>
      ) : filters.side === "sell" ? (
        <SellTable listings={visibleListings} now={now} />
      ) : (
        <BuyTable requests={visibleRequests} now={now} />
      )}

      <p className="meta">
        Showing {showing} of {total}. <SourceLabel source="demo" />
      </p>
    </div>
  );
}

function Field({
  id,
  label,
  children,
}: {
  id: string;
  label: string;
  children: React.ReactNode;
}) {
  return (
    <div className="field">
      <label className="field__label" htmlFor={id}>
        {label}
      </label>
      {children}
    </div>
  );
}

function FilterSheet({
  children,
  onClose,
}: {
  children: React.ReactNode;
  onClose: () => void;
}) {
  return (
    <div
      className="sheet"
      role="dialog"
      aria-modal="true"
      aria-label="Market filters"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
      }}
    >
      <div className="sheet__panel stack-5">
        <div className="section-head">
          <h2 className="subheading">Filters</h2>
          <Button variant="quiet" onClick={onClose} autoFocus>
            Done
          </Button>
        </div>
        {children}
      </div>
    </div>
  );
}

function eligibilityTone(state: SellListing["yourEligibility"]) {
  return state === "approved" ? "positive" : state === "pending" ? "neutral" : "caution";
}

function SellTable({
  listings,
  now,
}: {
  readonly listings: readonly SellListing[];
  readonly now: number;
}) {
  return (
    <Card flush>
      <div className="table-wrap">
        <table className="table">
          <caption className="sr-only">Bonds for sale</caption>
          <thead>
            <tr>
              <th scope="col">Bond</th>
              <th scope="col">Issuer</th>
              <th scope="col">Type</th>
              <th scope="col" className="table__numeric">
                Coupon
              </th>
              <th scope="col">Maturity</th>
              <th scope="col" className="table__numeric">
                Available
              </th>
              <th scope="col" className="table__numeric">
                Minimum
              </th>
              <th scope="col">You</th>
              <th scope="col">Expires</th>
              <th scope="col">
                <span className="sr-only">Action</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {listings.map((l) => (
              <tr key={l.id}>
                <td>
                  <Link href={`/market/sell/${l.id}`} className="table__primary">
                    {l.bond.name}
                  </Link>
                  <div className="meta">{l.bond.identifier}</div>
                </td>
                <td>{l.bond.issuer}</td>
                <td>{INSTRUMENT_LABEL[l.bond.instrumentType]}</td>
                <td className="table__numeric">{l.bond.couponPercent.toFixed(3)}%</td>
                <td>{l.bond.maturity}</td>
                <td className="table__numeric">{l.quantityAvailable.base.toString()}</td>
                <td className="table__numeric">{l.minimumQuantity.base.toString()}</td>
                <td>
                  <Badge tone={eligibilityTone(l.yourEligibility)}>
                    {l.yourEligibility === "approved" ? "Approved" : "Not approved"}
                  </Badge>
                </td>
                <td className="meta">{formatRelative(l.expiresAt, now)}</td>
                <td>
                  <Link href={`/market/sell/${l.id}`} className="btn btn--secondary">
                    {l.isYours ? "Manage" : "Request terms"}
                  </Link>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="cards-fallback rows">
        {listings.map((l) => (
          <Link key={l.id} href={`/market/sell/${l.id}`} className="rows__item">
            <div className="rows__main">
              <p className="rows__title">{l.bond.name}</p>
              <p className="rows__sub">
                {l.bond.issuer} · {l.bond.couponPercent.toFixed(3)}% · {l.bond.maturity}
              </p>
              <p className="meta">
                {l.quantityAvailable.base.toString()} available · min{" "}
                {l.minimumQuantity.base.toString()} · expires{" "}
                {formatRelative(l.expiresAt, now)}
              </p>
            </div>
            <div className="rows__end">
              <Badge tone={eligibilityTone(l.yourEligibility)}>
                {l.yourEligibility === "approved" ? "Approved" : "Not approved"}
              </Badge>
            </div>
          </Link>
        ))}
      </div>
    </Card>
  );
}

function BuyTable({
  requests,
  now,
}: {
  readonly requests: readonly BuyRequest[];
  readonly now: number;
}) {
  return (
    <Card flush>
      <div className="table-wrap">
        <table className="table">
          <caption className="sr-only">Requests to buy</caption>
          <thead>
            <tr>
              <th scope="col">Wanted</th>
              <th scope="col">Type</th>
              <th scope="col">Currency</th>
              <th scope="col">Maturity range</th>
              <th scope="col" className="table__numeric">
                Quantity
              </th>
              <th scope="col">Buyer</th>
              <th scope="col">You</th>
              <th scope="col">Expires</th>
              <th scope="col">
                <span className="sr-only">Action</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {requests.map((r) => (
              <tr key={r.id}>
                <td>
                  <Link href={`/market/buy/${r.id}`} className="table__primary">
                    {r.bond?.name ?? r.wantedIssuer}
                  </Link>
                  {r.bond ? <div className="meta">{r.bond.identifier}</div> : null}
                </td>
                <td>{INSTRUMENT_LABEL[r.instrumentType]}</td>
                <td>{r.currency}</td>
                <td className="meta">
                  {r.maturityFrom} to {r.maturityTo}
                </td>
                <td className="table__numeric">{r.quantityWanted.base.toString()}</td>
                <td>{partyLabel(r.buyer)}</td>
                <td>
                  <Badge tone={eligibilityTone(r.yourEligibility)}>
                    {r.yourEligibility === "approved" ? "Approved" : "Not approved"}
                  </Badge>
                </td>
                <td className="meta">{formatRelative(r.expiresAt, now)}</td>
                <td>
                  <Link href={`/market/buy/${r.id}`} className="btn btn--secondary">
                    {r.isYours ? "Manage" : "Respond"}
                  </Link>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="cards-fallback rows">
        {requests.map((r) => (
          <Link key={r.id} href={`/market/buy/${r.id}`} className="rows__item">
            <div className="rows__main">
              <p className="rows__title">{r.bond?.name ?? r.wantedIssuer}</p>
              <p className="rows__sub">
                {partyLabel(r.buyer)} · {r.quantityWanted.base.toString()} wanted ·{" "}
                {r.currency}
              </p>
              <p className="meta">
                {r.maturityFrom} to {r.maturityTo} · expires{" "}
                {formatRelative(r.expiresAt, now)}
              </p>
            </div>
          </Link>
        ))}
      </div>
    </Card>
  );
}
