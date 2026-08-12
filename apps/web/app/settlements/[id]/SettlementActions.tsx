"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";
import type { Settlement } from "@/lib/domain";

/**
 * The one primary action a settlement is waiting for, and it really does it.
 *
 * Which step is next is derived from the settlement's own state rather than
 * passed in, so the button can never offer something the settlement is not
 * ready for. If no step applies the component renders nothing at all — an
 * always-present button that sometimes does nothing is worse than no button.
 */

type Step = "confirm" | "reserve" | "verify" | "exchange" | "return" | "close";

function nextStep(settlement: Settlement): { step: Step; label: string } | undefined {
  switch (settlement.state) {
    case "waiting-for-other-party":
      return { step: "confirm", label: "Confirm this settlement" };
    case "ready-to-reserve":
      return { step: "reserve", label: "Reserve funds" };
    case "ready-to-exchange":
      return { step: "exchange", label: "Complete the exchange" };
    case "completed":
      return { step: "return", label: "Return unused funds" };
    case "funds-returned":
      return { step: "close", label: "Close the trade" };
    default:
      return undefined;
  }
}

export function SettlementActions({ settlement }: { readonly settlement: Settlement }) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const next = nextStep(settlement);
  if (!next) return null;

  async function run() {
    if (busy || !next) return;
    setBusy(true);
    setError(null);

    const result = await getAdapter().advance(settlement.id, next.step);
    if (result.ok) {
      // Re-fetch the server component so the timeline, status and next action
      // all move together rather than this component holding a divergent copy.
      router.refresh();
    } else {
      setError(result.error.message);
    }
    setBusy(false);
  }

  return (
    <Card variant="accent">
      <div className="stack-5">
        <p className="subheading">{next.label}</p>
        <p>
          {settlement.nextAction?.description ?? "This is the next step for this trade."}
        </p>

        {error ? (
          <Note tone="critical" role="alert">
            {error}
          </Note>
        ) : null}

        <div className="form-actions">
          <Button variant="primary" size="lg" onClick={run} busy={busy}>
            {busy ? "Working…" : next.label}
          </Button>
        </div>

        <p className="meta">
          This is demonstration data, so the step is simulated locally. No transaction is
          submitted and no signature is produced.
        </p>
      </div>
    </Card>
  );
}
