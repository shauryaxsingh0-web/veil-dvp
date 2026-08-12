import Link from "next/link";
import { Card } from "@/components/ui/Card";

export default function SettlementNotFound() {
  return (
    <div className="page page--narrow">
      <Card raised>
        <div className="stack-5">
          <div className="stack">
            <h1 className="title">Settlement not found</h1>
            <p className="lede">
              This settlement does not exist, or it has been closed and its records
              removed.
            </p>
          </div>
          <Link href="/" className="btn btn--primary">
            Back to overview
          </Link>
        </div>
      </Card>
    </div>
  );
}
