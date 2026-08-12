import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { AdvancedDetails } from "./AdvancedDetails";
import { PaymentReveal } from "./PaymentReveal";
import { Badge } from "@/components/ui/Badge";
import { Card } from "@/components/ui/Card";
import { DataList, DataRow } from "@/components/ui/DataList";
import { Note } from "@/components/ui/Note";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { Timeline } from "@/components/ui/Timeline";
import { getAdapter } from "@/lib/adapter";
import type { Settlement } from "@/lib/domain";
import { formatAmount, formatRelative, formatTimestamp, partyLabel } from "@/lib/format";

export const dynamic = "force-dynamic";

export const metadata: Metadata = { title: "Settlement" };

const STATE_TEXT: Record<Settlement["state"], string> = {
  "waiting-for-other-party": "Waiting for the other party",
  "ready-to-reserve": "Ready to reserve funds",
  "ready-to-exchange": "Ready to exchange",
  completed: "Exchange completed",
  "funds-returned": "Unused funds returned",
  closed: "Complete",
  expired: "Expired",
  cancelled: "Cancelled",
};

export default async function SettlementPage({
  params,
}: {
  // Next 16: route params arrive as a Promise.
  params: Promise<{ id: string }>;
}) {
  const { id } = await params;
  const adapter = getAdapter();
  const settlement = await adapter.getSettlement(id);
  if (!settlement) notFound();

  const now = await adapter.now();
  const finished = settlement.state === "closed" || settlement.state === "funds-returned";
  const allChecksPassed = settlement.participantChecks.every(
    (c) => c.status === "approved" || c.status === "not-required",
  );

  return (
    <div className="page stack-6">
      {/* ---- Headline: status, and what happens next ------------------- */}
      <div className="stack">
        <div className="row row--wrap" style={{ gap: "var(--space-3)" }}>
          <span className="label-caps">{settlement.reference}</span>
          <SourceLabel source={settlement.source} />
        </div>
        <h1 className="title">{STATE_TEXT[settlement.state]}</h1>
        {settlement.nextAction && settlement.nextAction.who !== "nobody" ? (
          <p className="lede">{settlement.nextAction.description}</p>
        ) : (
          <p className="lede">
            Everything is finished. Both sides received what they agreed.
          </p>
        )}
      </div>

      {/* ---- One primary action, one recovery action ------------------- */}
      {settlement.nextAction && settlement.nextAction.who === "you" ? (
        <Card variant="accent">
          <div className="stack-5">
            <p className="subheading">{settlement.nextAction.label}</p>
            <p>{settlement.nextAction.description}</p>
            <div className="form-actions">
              <Link href={`/demo`} className="btn btn--primary btn--lg">
                {settlement.nextAction.label}
              </Link>
              <Link href="/" className="btn btn--quiet">
                Not now
              </Link>
            </div>
          </div>
        </Card>
      ) : null}

      {finished ? (
        <Card variant="accent">
          <div className="stack-5">
            <p className="subheading">This trade is complete</p>
            <p>
              The asset was delivered, the payment was verified, and everything unused was
              returned.
            </p>
            <div className="form-actions">
              <Link
                href={`/settlements/${settlement.id}/receipt`}
                className="btn btn--primary btn--lg"
              >
                View receipt
              </Link>
            </div>
          </div>
        </Card>
      ) : null}

      {/* ---- The facts, in plain language ------------------------------ */}
      <Card>
        <div className="stack-5">
          <h2 className="heading">Details</h2>
          <DataList>
            <DataRow label="Seller">
              {partyLabel(settlement.seller)}
              <p className="address" title={settlement.seller.address}>
                {settlement.seller.address}
              </p>
            </DataRow>
            <DataRow label="Buyer">
              {partyLabel(settlement.buyer)}
              <p className="address" title={settlement.buyer.address}>
                {settlement.buyer.address}
              </p>
            </DataRow>
            <DataRow label="Asset being sold">
              <span className="numeric">{formatAmount(settlement.quantity)}</span>
              <p className="meta">{settlement.assetSold.name}</p>
            </DataRow>
            <DataRow label="Payment">
              <PaymentReveal id={settlement.id} />
              <p className="meta">Protected. Only the two parties can see this amount.</p>
            </DataRow>
            {settlement.amountReserved ? (
              <DataRow label="Amount reserved">
                <span className="numeric">{formatAmount(settlement.amountReserved)}</span>
                <p className="meta">
                  Set above the payment so the payment stays private.
                </p>
              </DataRow>
            ) : null}
            {settlement.amountReturned ? (
              <DataRow label="Returned to buyer">
                <span className="numeric">{formatAmount(settlement.amountReturned)}</span>
              </DataRow>
            ) : null}
            <DataRow label="Participant checks">
              <Badge tone={allChecksPassed ? "positive" : "critical"} dot>
                {allChecksPassed ? "All parties approved" : "A party is not approved"}
              </Badge>
            </DataRow>
            <DataRow label="Created">{formatTimestamp(settlement.createdAt)}</DataRow>
            <DataRow label={finished ? "Expired" : "Expires"}>
              {formatTimestamp(settlement.expiresAt)}
              <p className="meta">{formatRelative(settlement.expiresAt, now)}</p>
            </DataRow>
          </DataList>
        </div>
      </Card>

      {/* ---- Timeline --------------------------------------------------- */}
      <Card>
        <div className="stack-5">
          <h2 className="heading">Progress</h2>
          <Timeline stages={settlement.stages} />
        </div>
      </Card>

      {settlement.source === "demo" ? (
        <Note tone="caution">
          This settlement is demonstration data. Nothing shown here happened on a
          blockchain, and no transaction signatures exist for it.
        </Note>
      ) : null}

      <AdvancedDetails advanced={settlement.advanced} />
    </div>
  );
}
