import Link from "next/link";
import { Badge } from "@/components/ui/Badge";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";
import { formatRelative } from "@/lib/format";

export const dynamic = "force-dynamic";

/**
 * The demo workspace answers three questions and stops:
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
  const [allActions, summary, allActivity, now] = await Promise.all([
    adapter.actionsNeedingYou(),
    adapter.dashboardSummary(),
    adapter.activity(12),
    adapter.now(),
  ]);

  // The demo adapter still contains dormant discovery fixtures so that we do
  // not need a risky deletion before the event. The release surface is
  // settlement-only, therefore those records are filtered at the boundary.
  const actions = allActions.filter((action) => action.href.startsWith("/settlements/"));
  const activity = allActivity
    .filter((entry) => entry.href.startsWith("/settlements/"))
    .slice(0, 5);

  return (
    <div className="page stack-7">
      {/* ---- Explicitly simulated workspace ----------------------------- */}
      <section className="stack-5">
        <div className="stack">
          <Badge tone="neutral">Simulated product walkthrough</Badge>
          <h1 className="display">Demo workspace</h1>
          <p className="lede">
            Create and inspect a private asset-for-payment settlement without using real
            assets or sending a blockchain transaction.
          </p>
        </div>
        <div className="hero-actions">
          <Link href="/devnet" className="btn btn--primary btn--lg">
            Open live devnet
          </Link>
          <Link href="/settlements/new" className="btn btn--primary btn--lg">
            Create settlement
          </Link>
          <Link href="/demo" className="btn btn--secondary btn--lg">
            Run guided demo
          </Link>
        </div>
        <Note tone="info">
          The dashboard below remains a simulated product walkthrough. The separate
          <strong> Live devnet</strong> workspace sends wallet-approved test transactions
          to the deployed public Solana devnet program.
        </Note>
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

      {/* ---- Three settlement numbers, no portfolio claims ------------- */}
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
