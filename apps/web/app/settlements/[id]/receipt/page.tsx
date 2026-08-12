import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { DownloadEvidence } from "./DownloadEvidence";
import { PaymentReveal } from "../PaymentReveal";
import { Badge } from "@/components/ui/Badge";
import { DataList, DataRow } from "@/components/ui/DataList";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { getAdapter } from "@/lib/adapter";
import { formatAmount, formatTimestamp, partyLabel } from "@/lib/format";

export const dynamic = "force-dynamic";
export const metadata: Metadata = { title: "Receipt" };

export default async function ReceiptPage({
  params,
}: {
  params: Promise<{ id: string }>;
}) {
  const { id } = await params;
  const settlement = await getAdapter().getSettlement(id);
  if (!settlement) notFound();

  const completedAt =
    settlement.stages.find((s) => s.id === "closed")?.at ?? settlement.createdAt;
  const checksPassed = settlement.participantChecks.every(
    (c) => c.status === "approved" || c.status === "not-required",
  );

  return (
    <div className="page page--narrow stack-6">
      <div className="receipt">
        <div className="receipt__head">
          <div className="receipt__seal" aria-hidden="true">
            <svg width="22" height="22" viewBox="0 0 24 24" fill="none">
              <path
                d="m5 12.5 4.5 4.5L19 7.5"
                stroke="currentColor"
                strokeWidth="2.2"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </div>
          <h1 className="title">Exchange completed</h1>
          <p className="body-secondary" style={{ marginTop: "var(--space-2)" }}>
            {settlement.reference} · {formatTimestamp(completedAt)}
          </p>
        </div>

        <div className="receipt__body stack-6">
          <DataList>
            <DataRow label="Asset delivered">
              <span className="numeric" style={{ fontWeight: 600 }}>
                {formatAmount(settlement.quantity)}
              </span>
              <p className="meta">
                {settlement.assetSold.name} · to {partyLabel(settlement.buyer)}
              </p>
            </DataRow>

            <DataRow label="Payment">
              <Badge tone="positive" dot>
                Verified
              </Badge>
              <p className="meta" style={{ marginTop: "var(--space-2)" }}>
                The program confirmed the exact agreed amount was paid.
              </p>
            </DataRow>

            <DataRow label="Private agreed payment">
              {/* Masked on a receipt too. Revealing is a local, deliberate act. */}
              <PaymentReveal id={settlement.id} />
              <p className="meta">Protected — not published anywhere.</p>
            </DataRow>

            {settlement.amountReturned ? (
              <DataRow label="Unused funds returned">
                <span className="numeric">{formatAmount(settlement.amountReturned)}</span>
                <p className="meta">
                  Returned in full to {partyLabel(settlement.buyer)}.
                </p>
              </DataRow>
            ) : null}

            <DataRow label="Participant checks">
              <Badge tone={checksPassed ? "positive" : "critical"} dot>
                {checksPassed ? "Passed" : "Failed"}
              </Badge>
            </DataRow>

            <DataRow label="Secure trade accounts">
              <Badge tone="positive" dot>
                Closed
              </Badge>
              <p className="meta">Deposits refunded to whoever paid them.</p>
            </DataRow>

            <DataRow label="Seller">
              {partyLabel(settlement.seller)}
              <p className="address">{settlement.seller.address}</p>
            </DataRow>
            <DataRow label="Buyer">
              {partyLabel(settlement.buyer)}
              <p className="address">{settlement.buyer.address}</p>
            </DataRow>
          </DataList>
        </div>

        <div className="receipt__foot">
          <DownloadEvidence settlement={settlement} />
          <Link href={`/settlements/${settlement.id}`} className="btn btn--secondary">
            View advanced technical proof
          </Link>
          <span style={{ marginLeft: "auto", alignSelf: "center" }}>
            <SourceLabel source={settlement.source} />
          </span>
        </div>
      </div>

      <p className="meta">
        Veil is an unaudited predeployment prototype. This receipt records a settlement of
        mock assets and is not a financial instrument.
      </p>
    </div>
  );
}
