"use client";

import Link from "next/link";
import { useEffect } from "react";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";

/**
 * Route-level error boundary.
 *
 * Deliberately does not print `error.message`: an exception raised anywhere
 * near a settlement could carry a confidential amount in its text, and this
 * component cannot know which. The digest is a server-side identifier and is
 * safe to show.
 */
export default function RouteError({
  error,
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  useEffect(() => {
    // No console.error with the error object, for the same reason.
    // Wiring a reporter here would need the same care.
  }, [error]);

  return (
    <div className="page page--narrow">
      <Card raised>
        <div className="stack-5">
          <div className="stack">
            <h1 className="title">Something went wrong</h1>
            <p className="lede">
              The page could not be shown. Nothing was submitted, and no settlement was
              changed.
            </p>
          </div>
          {error.digest ? (
            <p className="meta">
              Reference: <span className="mono">{error.digest}</span>
            </p>
          ) : null}
          <div className="row row--wrap">
            <Button variant="primary" onClick={reset}>
              Try again
            </Button>
            <Link className="btn btn--secondary" href="/">
              Back to overview
            </Link>
          </div>
        </div>
      </Card>
    </div>
  );
}
