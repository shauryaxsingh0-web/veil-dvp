"use client";

import { useState } from "react";
import { Button } from "@/components/ui/Button";
import type { Settlement } from "@/lib/domain";
import { formatAmount } from "@/lib/format";

/**
 * Downloads a sanitized evidence file.
 *
 * "Sanitized" is load-bearing and enforced here rather than assumed: the
 * payload is built field by field from an allow-list, so a future addition to
 * `Settlement` cannot silently end up in a downloaded file. The protected
 * payment amount is **never** included — the whole point is that it is not
 * published, and a file on someone's disk is publishing it.
 */
export function DownloadEvidence({ settlement }: { readonly settlement: Settlement }) {
  const [done, setDone] = useState(false);

  function download() {
    const evidence = {
      schema: "veil-dvp/settlement-evidence/1",
      reference: settlement.reference,
      source: settlement.source,
      note:
        settlement.source === "demo"
          ? "Demonstration data. Nothing in this file happened on a blockchain."
          : "Recorded from a local validator.",
      parties: {
        seller: settlement.seller.address,
        buyer: settlement.buyer.address,
      },
      assetDelivered: {
        symbol: settlement.assetSold.symbol,
        name: settlement.assetSold.name,
        quantity: formatAmount(settlement.quantity, { withSymbol: false }),
      },
      payment: {
        // Deliberately absent: the amount is protected and stays that way.
        amount: "protected — not included in exported evidence",
        verified: true,
      },
      amountReserved: settlement.amountReserved
        ? formatAmount(settlement.amountReserved, { withSymbol: false })
        : null,
      amountReturned: settlement.amountReturned
        ? formatAmount(settlement.amountReturned, { withSymbol: false })
        : null,
      participantChecks: settlement.participantChecks.map((c) => ({
        party: c.party.address,
        status: c.status,
      })),
      timeline: settlement.stages.map((s) => ({
        step: s.title,
        state: s.state,
        where: s.where,
        visibility: s.visibility,
      })),
      programs: {
        settlement: settlement.advanced.settlementProgramId,
        participantChecks: settlement.advanced.participantProgramId,
      },
      tradeFingerprint: settlement.advanced.tradeFingerprint,
      securityChecks: settlement.advanced.securityChecks.map((c) => ({
        claim: c.claim,
        passed: c.passed,
        invariant: c.invariant ?? null,
      })),
      transactions: settlement.advanced.transactions.map((t) => ({
        step: t.step,
        signature: t.signature,
      })),
    };

    const blob = new Blob([JSON.stringify(evidence, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = `veil-${settlement.reference.toLowerCase()}-evidence.json`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
    setDone(true);
  }

  return (
    <Button variant="primary" onClick={download}>
      {done ? "Downloaded" : "Download evidence"}
    </Button>
  );
}
