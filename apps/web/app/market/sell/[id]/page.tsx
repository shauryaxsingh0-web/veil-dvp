import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { RequestTermsForm } from "./RequestTermsForm";
import { Badge } from "@/components/ui/Badge";
import { Card } from "@/components/ui/Card";
import { DataList, DataRow } from "@/components/ui/DataList";
import { Note } from "@/components/ui/Note";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { getAdapter } from "@/lib/adapter";
import { ELIGIBILITY_LABEL, INSTRUMENT_LABEL } from "@/lib/domain";
import { formatRelative, partyLabel } from "@/lib/format";

export const metadata: Metadata = { title: "Bond opportunity" };
export const dynamic = "force-dynamic";

export default async function SellListingPage({
  params,
}: {
  params: Promise<{ id: string }>;
}) {
  const { id } = await params;
  const adapter = getAdapter();
  const listing = await adapter.getSellListing(id);
  if (!listing) notFound();
  const now = await adapter.now();

  const approved = listing.yourEligibility === "approved";

  return (
    <div className="page page--narrow stack-6">
      <div className="stack">
        <div className="row row--wrap" style={{ gap: "var(--space-3)" }}>
          <span className="label-caps">For sale</span>
          <SourceLabel source={listing.source} />
        </div>
        <h1 className="title">{listing.bond.name}</h1>
        <p className="lede">
          Offered by {partyLabel(listing.seller)}
          {listing.isYours ? " — this is your listing" : ""}.
        </p>
      </div>

      <Card>
        <div className="stack-5">
          <h2 className="heading">The bond</h2>
          <DataList>
            <DataRow label="Issuer">{listing.bond.issuer}</DataRow>
            <DataRow label="Identifier">
              <span className="mono">{listing.bond.identifier}</span>
              <p className="meta">A mock identifier. Not a real security.</p>
            </DataRow>
            <DataRow label="Instrument type">
              {INSTRUMENT_LABEL[listing.bond.instrumentType]}
            </DataRow>
            <DataRow label="Currency">{listing.bond.currency}</DataRow>
            <DataRow label="Coupon">
              <span className="numeric">{listing.bond.couponPercent.toFixed(3)}%</span>
            </DataRow>
            <DataRow label="Maturity">{listing.bond.maturity}</DataRow>
            <DataRow label="Quantity available">
              <span className="numeric">{listing.quantityAvailable.base.toString()}</span>
            </DataRow>
            <DataRow label="Minimum parcel">
              <span className="numeric">{listing.minimumQuantity.base.toString()}</span>
              <p className="meta">The smallest amount this seller will trade.</p>
            </DataRow>
            <DataRow label="Your participant checks">
              <Badge tone={approved ? "positive" : "caution"} dot>
                {ELIGIBILITY_LABEL[listing.yourEligibility]}
              </Badge>
            </DataRow>
            <DataRow label="Settlement readiness">
              <Badge tone={listing.settlementReady ? "positive" : "neutral"}>
                {listing.settlementReady ? "Ready to settle now" : "Not ready yet"}
              </Badge>
            </DataRow>
            <DataRow label="Offer expires">
              {formatRelative(listing.expiresAt, now)}
            </DataRow>
            <DataRow label="Payment">
              <Badge tone="positive" dot>
                {listing.paymentPreference === "protected" ? "Protected" : "Public"}
              </Badge>
              <p className="meta">
                The amount is agreed privately between the two of you. It is not published
                here or anywhere else.
              </p>
            </DataRow>
          </DataList>
        </div>
      </Card>

      {listing.isYours ? (
        <Card variant="accent">
          <div className="stack-5">
            <p className="subheading">This is your listing</p>
            <p>
              Institutions that are approved for this bond can see it and ask you for
              terms. You will be notified here when they do.
            </p>
            <div className="form-actions">
              <Link href="/market" className="btn btn--secondary">
                Back to market
              </Link>
            </div>
          </div>
        </Card>
      ) : approved ? (
        <RequestTermsForm
          listingId={listing.id}
          symbol={listing.bond.symbol}
          minimum={listing.minimumQuantity.base.toString()}
          available={listing.quantityAvailable.base.toString()}
        />
      ) : (
        <Note tone="caution">
          <strong>You cannot trade this bond yet.</strong>{" "}
          {ELIGIBILITY_LABEL[listing.yourEligibility]}. The check runs on the asset
          itself, so it applies wherever the bond is traded. Ask your administrator to
          approve you.
        </Note>
      )}
    </div>
  );
}
