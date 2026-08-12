import Link from "next/link";
import { Card } from "@/components/ui/Card";

export default function NotFound() {
  return (
    <div className="page page--narrow">
      <Card raised>
        <div className="stack-5">
          <div className="stack">
            <h1 className="title">Page not found</h1>
            <p className="lede">
              That page does not exist, or the settlement has been closed.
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
