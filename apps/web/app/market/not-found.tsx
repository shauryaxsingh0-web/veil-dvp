import Link from "next/link";
import { Card } from "@/components/ui/Card";

export default function MarketNotFound() {
  return (
    <div className="page page--narrow">
      <Card raised>
        <div className="stack-5">
          <div className="stack">
            <h1 className="title">Opportunity not found</h1>
            <p className="lede">
              This listing or request has expired, been withdrawn, or never existed.
            </p>
          </div>
          <div className="form-actions">
            <Link href="/market" className="btn btn--primary">
              Back to market
            </Link>
          </div>
        </div>
      </Card>
    </div>
  );
}
