import Link from "next/link";
import { Badge } from "@/components/ui/Badge";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { getAdapter } from "@/lib/adapter";
import type { Bucket, Settlement } from "@/lib/domain";
import { formatAmount, formatRelative, partyLabel } from "@/lib/format";

export const dynamic = "force-dynamic";

const BUCKETS: readonly { id: Bucket; label: string; note: string }[] = [
  { id: "needs-action", label: "Needs action", note: "Waiting on you" },
  { id: "in-progress", label: "In progress", note: "Nothing required yet" },
  { id: "completed", label: "Completed", note: "Finished and closed" },
];

export default async function HomePage() {
  const adapter = getAdapter();
  const settlements = await adapter.listSettlements();
  const now = await adapter.now();

  const counts = BUCKETS.map((bucket) => ({
    ...bucket,
    count: settlements.filter((s) => s.bucket === bucket.id).length,
  }));

  const recent = [...settlements].sort((a, b) => b.createdAt - a.createdAt).slice(0, 5);

  return (
    <div className="page stack-7">
      {/* ---- The ten-second explanation -------------------------------- */}
      <section className="stack-5">
        <div className="stack">
          <h1 className="display">Exchange assets and payment safely</h1>
          <p className="lede" style={{ maxWidth: "34rem" }}>
            Both sides exchange together, or nothing moves.
          </p>
        </div>

        <div className="row row--wrap">
          <Link href="/settlements/new" className="btn btn--primary btn--lg">
            Create settlement
          </Link>
          <Link href="/demo" className="btn btn--secondary btn--lg">
            See a guided example
          </Link>
        </div>

        {/* Two small assurances, not a metrics wall. */}
        <div className="row row--wrap" style={{ gap: "var(--space-3)" }}>
          <Badge tone="positive" dot>
            Payment amounts protected
          </Badge>
          <Badge tone="positive" dot>
            Participants checked
          </Badge>
          <SourceLabel source={adapter.source === "localnet" ? "localnet" : "demo"} />
        </div>
      </section>

      {/* ---- Three categories ------------------------------------------ */}
      <section className="stack-5" aria-labelledby="categories">
        <h2 id="categories" className="heading">
          Your settlements
        </h2>
        <div className="tiles">
          {counts.map((bucket) => (
            <div
              key={bucket.id}
              className="tile"
              data-emphasis={bucket.id === "needs-action"}
            >
              <p className="tile__count numeric">{bucket.count}</p>
              <p className="tile__label">{bucket.label}</p>
              <p className="tile__note">{bucket.note}</p>
            </div>
          ))}
        </div>
      </section>

      {/* ---- Recent ------------------------------------------------------ */}
      <section className="stack-5" aria-labelledby="recent">
        <div className="row row--between row--wrap">
          <h2 id="recent" className="heading">
            Recent
          </h2>
        </div>

        {recent.length === 0 ? (
          <Card>
            <EmptyState
              title="No settlements yet"
              action={
                <Link href="/settlements/new" className="btn btn--primary">
                  Create settlement
                </Link>
              }
            >
              When you create a settlement it will appear here, with whatever is waiting
              on you shown first.
            </EmptyState>
          </Card>
        ) : (
          <Card flush>
            <div className="rows">
              {recent.map((settlement) => (
                <SettlementRow key={settlement.id} settlement={settlement} now={now} />
              ))}
            </div>
          </Card>
        )}
      </section>
    </div>
  );
}

function SettlementRow({
  settlement,
  now,
}: {
  readonly settlement: Settlement;
  readonly now: number;
}) {
  const waitingOnYou = settlement.nextAction?.who === "you";

  return (
    <Link href={`/settlements/${settlement.id}`} className="rows__item">
      <div className="rows__main">
        <p className="rows__title">
          {formatAmount(settlement.quantity)} to {partyLabel(settlement.buyer)}
        </p>
        <p className="rows__sub">
          {settlement.reference} · {STATE_TEXT[settlement.state]}
          {settlement.state === "waiting-for-other-party"
            ? ` · expires ${formatRelative(settlement.expiresAt, now)}`
            : ""}
        </p>
      </div>
      <div className="rows__end">
        {waitingOnYou ? <Badge tone="caution">Needs you</Badge> : null}
        <Badge tone={settlement.bucket === "completed" ? "positive" : "neutral"}>
          {BUCKET_TEXT[settlement.bucket]}
        </Badge>
      </div>
    </Link>
  );
}

const STATE_TEXT: Record<Settlement["state"], string> = {
  "waiting-for-other-party": "Waiting for the other party",
  "ready-to-reserve": "Ready to reserve funds",
  "ready-to-exchange": "Ready to exchange",
  completed: "Exchange completed",
  "funds-returned": "Unused funds returned",
  closed: "Closed",
  expired: "Expired",
  cancelled: "Cancelled",
};

const BUCKET_TEXT: Record<Bucket, string> = {
  "needs-action": "Needs action",
  "in-progress": "In progress",
  completed: "Completed",
};

export { STATE_TEXT, BUCKET_TEXT };
