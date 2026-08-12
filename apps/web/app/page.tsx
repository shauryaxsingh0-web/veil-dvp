import Link from "next/link";
import { Badge } from "@/components/ui/Badge";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { getAdapter } from "@/lib/adapter";
import { formatRelative, partyLabel } from "@/lib/format";

export const dynamic = "force-dynamic";

/**
 * The dashboard answers four questions and stops:
 *
 *   What needs my attention?  What is moving?  What can I do next?
 *   What happened recently?
 *
 * Deliberately absent: compute units, transaction sizes, program identifiers
 * and any other protocol measurement. Those belong to a settlement, behind its
 * Advanced details, not on the first screen somebody sees.
 */
export default async function HomePage() {
  const adapter = getAdapter();
  const [actions, summary, activity, listings, requests, now] = await Promise.all([
    adapter.actionsNeedingYou(),
    adapter.dashboardSummary(),
    adapter.activity(5),
    adapter.listSellListings(),
    adapter.listBuyRequests(),
    adapter.now(),
  ]);

  const marketPreview = listings.filter((l) => !l.isYours).slice(0, 3);
  const requestPreview = requests.filter((r) => !r.isYours).slice(0, 2);

  return (
    <div className="page stack-7">
      {/* ---- Welcome ---------------------------------------------------- */}
      <section className="stack-5">
        <div className="stack">
          <h1 className="display">Good morning</h1>
          <p className="lede">Manage your bond opportunities and settlements.</p>
        </div>
        <div className="hero-actions">
          <Link href="/market" className="btn btn--primary btn--lg">
            Explore bonds
          </Link>
          <Link href="/settlements/new" className="btn btn--secondary btn--lg">
            Create settlement
          </Link>
        </div>
      </section>

      {/* ---- Needs your attention: the strongest section ----------------- */}
      <section className="stack-5" aria-labelledby="attention">
        <div className="section-head">
          <h2 id="attention" className="heading">
            Needs your attention
          </h2>
          {actions.length > 0 ? (
            <Badge
              tone={actions.some((a) => a.urgency === "urgent") ? "caution" : "neutral"}
            >
              {actions.length} {actions.length === 1 ? "item" : "items"}
            </Badge>
          ) : null}
        </div>

        {actions.length === 0 ? (
          <Card>
            <EmptyState title="Nothing is waiting on you">
              Everything in progress is with the other party. You will see it here the
              moment it needs you.
            </EmptyState>
          </Card>
        ) : (
          <Card flush>
            <div className="attention">
              {actions.map((action) => (
                <div
                  className="attention__item"
                  key={action.id}
                  data-urgency={action.urgency}
                >
                  <span className="attention__bar" aria-hidden="true" />
                  <div className="attention__main">
                    <p className="attention__title">{action.title}</p>
                    <p className="attention__desc">{action.description}</p>
                  </div>
                  <div className="attention__action">
                    <Link href={action.href} className="btn btn--secondary">
                      {action.actionLabel}
                    </Link>
                  </div>
                </div>
              ))}
            </div>
          </Card>
        )}
      </section>

      {/* ---- Four numbers, no more -------------------------------------- */}
      <section className="stack-5" aria-labelledby="summary">
        <h2 id="summary" className="heading">
          Summary
        </h2>
        <div className="tiles">
          <Link href="/settlements?tab=in-progress" className="tile">
            <p className="tile__count numeric">{summary.activeSettlements}</p>
            <p className="tile__label">Active settlements</p>
          </Link>
          <Link
            href="/settlements?tab=needs-action"
            className="tile"
            data-emphasis="true"
          >
            <p className="tile__count numeric">{summary.awaitingYou}</p>
            <p className="tile__label">Awaiting you</p>
          </Link>
          <Link href="/settlements?tab=completed" className="tile">
            <p className="tile__count numeric">{summary.completedThisMonth}</p>
            <p className="tile__label">Completed this month</p>
          </Link>
          <Link href="/assets" className="tile">
            <p className="tile__count numeric">{summary.bondsHeld}</p>
            <p className="tile__label">Bonds held</p>
          </Link>
        </div>
      </section>

      {/* ---- Market preview ---------------------------------------------- */}
      <section className="stack-5" aria-labelledby="market">
        <div className="section-head">
          <h2 id="market" className="heading">
            In the market
          </h2>
          <Link href="/market" className="btn btn--quiet">
            View market
          </Link>
        </div>

        <div className="tiles">
          <Card flush>
            <div style={{ padding: "var(--space-4) var(--space-5) 0" }}>
              <p className="label-caps">Bonds for sale</p>
            </div>
            <div className="rows">
              {marketPreview.map((listing) => (
                <Link
                  key={listing.id}
                  href={`/market/sell/${listing.id}`}
                  className="rows__item"
                >
                  <div className="rows__main">
                    <p className="rows__title">{listing.bond.name}</p>
                    <p className="rows__sub">
                      {listing.bond.issuer} · {listing.quantityAvailable.base.toString()}{" "}
                      available
                    </p>
                  </div>
                  <div className="rows__end">
                    <SourceLabel source={listing.source} />
                  </div>
                </Link>
              ))}
            </div>
          </Card>

          <Card flush>
            <div style={{ padding: "var(--space-4) var(--space-5) 0" }}>
              <p className="label-caps">Requests to buy</p>
            </div>
            <div className="rows">
              {requestPreview.map((request) => (
                <Link
                  key={request.id}
                  href={`/market/buy/${request.id}`}
                  className="rows__item"
                >
                  <div className="rows__main">
                    <p className="rows__title">{request.wantedIssuer}</p>
                    <p className="rows__sub">
                      {partyLabel(request.buyer)} ·{" "}
                      {request.quantityWanted.base.toString()} wanted
                    </p>
                  </div>
                  <div className="rows__end">
                    <SourceLabel source={request.source} />
                  </div>
                </Link>
              ))}
            </div>
          </Card>
        </div>
      </section>

      {/* ---- Recent activity --------------------------------------------- */}
      <section className="stack-5" aria-labelledby="activity">
        <div className="section-head">
          <h2 id="activity" className="heading">
            Recent activity
          </h2>
          <Link href="/settlements?tab=all" className="btn btn--quiet">
            View all history
          </Link>
        </div>

        {activity.length === 0 ? (
          <Card>
            <EmptyState title="No activity yet">
              Anything that happens to your settlements will appear here.
            </EmptyState>
          </Card>
        ) : (
          <Card flush>
            <ul className="feed">
              {activity.map((entry) => (
                <li key={entry.id}>
                  <Link href={entry.href} className="feed__item">
                    <span className="feed__dot" aria-hidden="true" />
                    <span className="feed__main">
                      <span className="feed__title">{entry.title}</span>
                      <span className="feed__detail"> {entry.detail}</span>
                    </span>
                    <span className="feed__when">{formatRelative(entry.at, now)}</span>
                  </Link>
                </li>
              ))}
            </ul>
          </Card>
        )}
      </section>
    </div>
  );
}
