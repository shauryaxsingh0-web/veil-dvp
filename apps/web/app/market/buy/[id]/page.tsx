import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { RespondForm } from "./RespondForm";
import { Badge } from "@/components/ui/Badge";
import { Card } from "@/components/ui/Card";
import { DataList, DataRow } from "@/components/ui/DataList";
import { Note } from "@/components/ui/Note";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { getAdapter } from "@/lib/adapter";
import { ELIGIBILITY_LABEL, INSTRUMENT_LABEL } from "@/lib/domain";
import { formatRelative, partyLabel } from "@/lib/format";

export const metadata: Metadata = { title: "Request to buy" };
export const dynamic = "force-dynamic";

export default async function BuyRequestPage({
  params,
}: {
  params: Promise<{ id: string }>;
}) {
  const { id } = await params;
  const adapter = getAdapter();
  const request = await adapter.getBuyRequest(id);
  if (!request) notFound();
  const now = await adapter.now();

  const approved = request.yourEligibility === "approved";

  return (
    <div className="page page--narrow stack-6">
      <div className="stack">
        <div className="row row--wrap" style={{ gap: "var(--space-3)" }}>
          <span className="label-caps">Wanted</span>
          <SourceLabel source={request.source} />
        </div>
        <h1 className="title">{request.bond?.name ?? request.wantedIssuer}</h1>
        <p className="lede">
          Requested by {partyLabel(request.buyer)}
          {request.isYours ? " — this is your request" : ""}.
        </p>
      </div>

      <Card>
        <div className="stack-5">
          <h2 className="heading">What they want</h2>
          <DataList>
            <DataRow label="Issuer">{request.wantedIssuer}</DataRow>
            {request.bond ? (
              <DataRow label="Identifier">
                <span className="mono">{request.bond.identifier}</span>
              </DataRow>
            ) : null}
            <DataRow label="Instrument type">
              {INSTRUMENT_LABEL[request.instrumentType]}
            </DataRow>
            <DataRow label="Currency">{request.currency}</DataRow>
            <DataRow label="Maturity range">
              {request.maturityFrom} to {request.maturityTo}
            </DataRow>
            <DataRow label="Quantity wanted">
              <span className="numeric">{request.quantityWanted.base.toString()}</span>
            </DataRow>
            <DataRow label="Your participant checks">
              <Badge tone={approved ? "positive" : "caution"} dot>
                {ELIGIBILITY_LABEL[request.yourEligibility]}
              </Badge>
            </DataRow>
            <DataRow label="Settlement preference">
              <Badge tone="positive" dot>
                {request.paymentPreference === "protected"
                  ? "Protected payment"
                  : "Public payment"}
              </Badge>
            </DataRow>
            <DataRow label="Request expires">
              {formatRelative(request.expiresAt, now)}
            </DataRow>
          </DataList>
        </div>
      </Card>

      {request.isYours ? (
        <Card variant="accent">
          <div className="stack-5">
            <p className="subheading">This is your request</p>
            <p>
              Approved holders of this kind of bond can see it and offer to sell to you.
              You will be notified here when they do.
            </p>
            <div className="form-actions">
              <Link href="/market?tab=buy" className="btn btn--secondary">
                Back to market
              </Link>
            </div>
          </div>
        </Card>
      ) : approved ? (
        <RespondForm
          requestId={request.id}
          symbol={request.quantityWanted.symbol}
          wanted={request.quantityWanted.base.toString()}
        />
      ) : (
        <Note tone="caution">
          <strong>You cannot trade this bond yet.</strong>{" "}
          {ELIGIBILITY_LABEL[request.yourEligibility]}. Ask your administrator to approve
          you before responding.
        </Note>
      )}
    </div>
  );
}
