"use client";

import Link from "next/link";
import { useMemo, useState } from "react";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { SourceLabel } from "@/components/ui/SourceLabel";
import type { Settlement } from "@/lib/domain";
import { formatRelative, partyLabel } from "@/lib/format";

/**
 * The settlement list and its history.
 *
 * Four tabs, then search and sort over the whole set. Statuses are the
 * plain-language ones from the domain — an internal state name is never shown.
 */

export const STATE_TEXT: Record<Settlement["state"], string> = {
  "waiting-for-other-party": "Waiting for buyer",
  "ready-to-reserve": "Ready to reserve funds",
  "ready-to-exchange": "Ready to exchange",
  completed: "Unused funds ready to return",
  "funds-returned": "Unused funds returned",
  closed: "Exchange complete",
  expired: "Expired",
  cancelled: "Cancelled",
};

type TabId = "needs-action" | "in-progress" | "completed" | "all";

const TABS: readonly { id: TabId; label: string }[] = [
  { id: "needs-action", label: "Needs action" },
  { id: "in-progress", label: "In progress" },
  { id: "completed", label: "Completed" },
  { id: "all", label: "All" },
];

type SortId = "recent" | "oldest" | "bond" | "institution" | "status";

export function SettlementsView({
  settlements,
  now,
  initialTab,
}: {
  readonly settlements: readonly Settlement[];
  readonly now: number;
  readonly initialTab?: string;
}) {
  const validTab = TABS.some((t) => t.id === initialTab)
    ? (initialTab as TabId)
    : "needs-action";
  const [tab, setTab] = useState<TabId>(validTab);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortId>("recent");
  const [privacy, setPrivacy] = useState<"any" | "protected" | "public">("any");

  const counts = useMemo(
    () => ({
      "needs-action": settlements.filter((s) => s.bucket === "needs-action").length,
      "in-progress": settlements.filter((s) => s.bucket === "in-progress").length,
      completed: settlements.filter((s) => s.bucket === "completed").length,
      all: settlements.length,
    }),
    [settlements],
  );

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    const filtered = settlements.filter((s) => {
      if (tab !== "all" && s.bucket !== tab) return false;
      if (privacy === "protected" && s.payment.kind !== "protected") return false;
      if (privacy === "public" && s.payment.kind === "protected") return false;
      if (!q) return true;
      return (
        s.reference.toLowerCase().includes(q) ||
        s.assetSold.name.toLowerCase().includes(q) ||
        s.assetSold.symbol.toLowerCase().includes(q) ||
        (s.buyer.name ?? "").toLowerCase().includes(q) ||
        (s.seller.name ?? "").toLowerCase().includes(q) ||
        STATE_TEXT[s.state].toLowerCase().includes(q)
      );
    });

    const sorted = [...filtered];
    sorted.sort((a, b) => {
      switch (sort) {
        case "oldest":
          return a.createdAt - b.createdAt;
        case "bond":
          return a.assetSold.name.localeCompare(b.assetSold.name);
        case "institution":
          return partyLabel(a.buyer).localeCompare(partyLabel(b.buyer));
        case "status":
          return STATE_TEXT[a.state].localeCompare(STATE_TEXT[b.state]);
        default:
          return b.createdAt - a.createdAt;
      }
    });
    return sorted;
  }, [settlements, tab, query, sort, privacy]);

  const filtersActive = query.trim() !== "" || privacy !== "any" || sort !== "recent";

  function reset() {
    setQuery("");
    setPrivacy("any");
    setSort("recent");
  }

  return (
    <div className="stack-5">
      <div className="tabs" role="tablist" aria-label="Settlement status">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            className="tabs__tab"
            aria-selected={tab === t.id}
            onClick={() => setTab(t.id)}
          >
            {t.label}
            <span className="tabs__count">{counts[t.id]}</span>
          </button>
        ))}
      </div>

      <Card>
        <div className="stack-4 filters">
          <div className="field">
            <label className="field__label" htmlFor="settlement-search">
              Search
            </label>
            <input
              id="settlement-search"
              type="search"
              className="field__control"
              placeholder="Reference, bond, institution or status"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>
          <div className="field">
            <label className="field__label" htmlFor="settlement-privacy">
              Payment
            </label>
            <select
              id="settlement-privacy"
              className="field__control"
              value={privacy}
              onChange={(e) => setPrivacy(e.target.value as typeof privacy)}
            >
              <option value="any">Any</option>
              <option value="protected">Protected payment</option>
              <option value="public">Public payment</option>
            </select>
          </div>
          <div className="field">
            <label className="field__label" htmlFor="settlement-sort">
              Sort by
            </label>
            <select
              id="settlement-sort"
              className="field__control"
              value={sort}
              onChange={(e) => setSort(e.target.value as SortId)}
            >
              <option value="recent">Newest first</option>
              <option value="oldest">Oldest first</option>
              <option value="bond">Bond</option>
              <option value="institution">Institution</option>
              <option value="status">Status</option>
            </select>
          </div>
        </div>
        {filtersActive ? (
          <div style={{ marginTop: "var(--space-4)" }}>
            <Button variant="quiet" onClick={reset}>
              Reset filters
            </Button>
          </div>
        ) : null}
      </Card>

      {visible.length === 0 ? (
        <Card>
          <EmptyState
            title="Nothing here"
            action={
              filtersActive ? (
                <Button variant="secondary" onClick={reset}>
                  Reset filters
                </Button>
              ) : (
                <Link href="/settlements/new" className="btn btn--primary">
                  Create settlement
                </Link>
              )
            }
          >
            {filtersActive
              ? "No settlement matches your search in this tab. Try another tab or clear the filters."
              : "Settlements you create or are invited to will appear here."}
          </EmptyState>
        </Card>
      ) : (
        <Card flush>
          <div className="table-wrap">
            <table className="table">
              <caption className="sr-only">
                Settlements, {TABS.find((t) => t.id === tab)?.label}
              </caption>
              <thead>
                <tr>
                  <th scope="col">Reference</th>
                  <th scope="col">Bond</th>
                  <th scope="col" className="table__numeric">
                    Quantity
                  </th>
                  <th scope="col">Other party</th>
                  <th scope="col">Payment</th>
                  <th scope="col">Status</th>
                  <th scope="col">Updated</th>
                </tr>
              </thead>
              <tbody>
                {visible.map((s) => (
                  <tr key={s.id}>
                    <td>
                      <Link href={`/settlements/${s.id}`} className="table__primary">
                        {s.reference}
                      </Link>
                    </td>
                    <td>{s.assetSold.name}</td>
                    <td className="table__numeric">{s.quantity.base.toString()}</td>
                    <td>{partyLabel(s.buyer)}</td>
                    <td>
                      <Badge
                        tone={s.payment.kind === "protected" ? "positive" : "neutral"}
                      >
                        {s.payment.kind === "protected" ? "Protected" : "Public"}
                      </Badge>
                    </td>
                    <td>{STATE_TEXT[s.state]}</td>
                    <td className="meta">{formatRelative(s.createdAt, now)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          {/* Cards below the table breakpoint: a seven-column table on a phone
              is unreadable however much it scrolls. */}
          <div className="cards-fallback rows">
            {visible.map((s) => (
              <Link key={s.id} href={`/settlements/${s.id}`} className="rows__item">
                <div className="rows__main">
                  <p className="rows__title">
                    {s.reference} · {s.assetSold.symbol}
                  </p>
                  <p className="rows__sub">
                    {s.quantity.base.toString()} · {partyLabel(s.buyer)} ·{" "}
                    {STATE_TEXT[s.state]}
                  </p>
                </div>
                <div className="rows__end">
                  {s.nextAction?.who === "you" ? (
                    <Badge tone="caution">Needs you</Badge>
                  ) : null}
                </div>
              </Link>
            ))}
          </div>
        </Card>
      )}

      <p className="meta">
        Showing {visible.length} of {settlements.length}{" "}
        {settlements.length === 1 ? "settlement" : "settlements"}.{" "}
        <SourceLabel source={settlements[0]?.source ?? "demo"} />
      </p>
    </div>
  );
}
