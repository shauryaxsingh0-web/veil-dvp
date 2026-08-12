"use client";

import Link from "next/link";
import { useCallback, useState } from "react";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Disclosure } from "@/components/ui/Disclosure";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";

/**
 * The guided demonstration.
 *
 * Built so somebody with no blockchain knowledge can follow it: one idea per
 * step, plain language, and the single most important moment — an underpayment
 * being refused — given a screen of its own rather than a line in a log.
 *
 * Raw validator output is not shown by default. It lives behind "Advanced
 * evidence" on the step it belongs to.
 */

type Outcome = "pending" | "ok" | "rejected";

interface Step {
  readonly id: string;
  readonly heading: string;
  /** One sentence. This is what a first-time viewer reads. */
  readonly plain: string;
  /** What changed, shown once the step has run. */
  readonly result: string;
  /** Optional technical evidence, collapsed. */
  readonly evidence?: string;
  /** The refusal step is styled and announced differently. */
  readonly kind?: "normal" | "refusal";
}

const STEPS: readonly Step[] = [
  {
    id: "list",
    heading: "The seller lists a bond",
    plain:
      "A dealer holding 100 mock treasury notes offers them on the market. The listing says what the bond is and how much is available — never a price.",
    result: "100 GILT-35 discoverable by approved institutions.",
    evidence:
      "Discovery is a noticeboard held by this application. It is not on a blockchain: the settlement programs have no listing model at all.",
  },
  {
    id: "find",
    heading: "A buyer finds it",
    plain:
      "An asset manager searches for the issuer and opens the opportunity. They can see the bond, the quantity and whether they are allowed to hold it.",
    result: "Opportunity opened. Participant checks show the buyer is approved.",
    evidence:
      "Eligibility is read from the Participant record the eligibility-hook program keeps for this mint.",
  },
  {
    id: "terms",
    heading: "The buyer requests private terms",
    plain:
      "They ask the seller for terms on the quantity they want. The payment is agreed between the two of them, off the record.",
    result: "Terms requested for 100 GILT-35. Payment agreed privately at 95,000.",
    evidence:
      "No price is published at any point. The agreed amount only ever exists as an encrypted commitment inside the settlement.",
  },
  {
    id: "create",
    heading: "The seller creates a settlement",
    plain:
      "A dealer offers 100 mock bonds. The price is agreed privately and committed to — written down in a form nobody else can read, but that cannot be changed later.",
    result: "100 GILT-35 reserved by the seller. The price is protected.",
    evidence:
      "create_quote_confidential — the asset moves into a program-controlled account and the price is stored as an encrypted commitment inside the signed terms hash.",
  },
  {
    id: "checks",
    heading: "The buyer is checked",
    plain:
      "Before anything can move, the buyer must be approved to hold this asset. The check runs on the asset itself, so it cannot be skipped by going around this application.",
    result: "Buyer approved. Jurisdiction on file: GB.",
    evidence:
      "The asset is a Token-2022 mint with a transfer hook. Token-2022 calls the eligibility-hook program on every transfer and honours a veto.",
  },
  {
    id: "confirm",
    heading: "The buyer confirms",
    plain:
      "The buyer agrees to the terms. Still nothing has been paid — agreeing and paying are separate.",
    result: "Both sides are now committed to the same terms.",
    evidence: "accept_quote — the settlement's status becomes Accepted.",
  },
  {
    id: "reserve",
    heading: "Funds are reserved privately",
    plain:
      "The buyer moves 120,000 into a secure trade account and it becomes protected. More than the price, deliberately: reserving exactly the price would give the price away.",
    result:
      "120,000 mUSD reserved. The balance is now unreadable to everyone except the buyer.",
    evidence:
      "prepare_confidential_escrow — four Token-2022 instructions signed by the program: reallocate, configure, deposit, apply. The buyer's encryption key is bound to the account; the program holds no key material.",
  },
  {
    id: "underpay",
    kind: "refusal",
    heading: "Someone tries to underpay",
    plain:
      "The buyer attempts to take the bonds while paying 90,000 instead of the agreed 95,000. Every individual proof they submit is mathematically valid.",
    result:
      "Payment rejected: the protected amount did not match the agreed price. No assets moved.",
    evidence:
      "AmountBindingCommitmentMismatch. The three standard transfer proofs establish that a transfer is well formed, but none of them says how much was sent — that is what INV-22 adds. The commitment fixed at creation time is what refuses this.",
  },
  {
    id: "exchange",
    heading: "The correct exchange succeeds",
    plain:
      "With the agreed amount, both sides move together in a single step. There is no moment where one has moved and the other has not.",
    result:
      "Exchange completed. The bonds and the payment moved in the same instruction.",
    evidence:
      "settle_confidential — 977 bytes, 21 accounts, both transfers emitted from one instruction so Solana's transaction atomicity provides delivery-versus-payment directly.",
  },
  {
    id: "received",
    heading: "Both sides receive what they agreed",
    plain:
      "The buyer holds 100 bonds. The seller decrypts exactly 95,000 with their own key — and the buyer cannot read the seller's balance.",
    result: "Buyer: 100 GILT-35. Seller: the agreed payment, verified and still private.",
    evidence:
      "The seller's balance decrypts to exactly the committed price under the seller's key; the buyer's key returns nothing on it.",
  },
  {
    id: "return",
    heading: "Unused funds are returned",
    plain:
      "The buyer reserved 120,000 and spent the agreed price. Everything left over goes back.",
    result: "25,000 mUSD returned to the buyer.",
    evidence:
      "withdraw_confidential_escrow — the remaining protected balance is converted back to a public balance and sent to the buyer, and the balance ciphertext is zeroed so the account can be closed.",
  },
  {
    id: "close",
    heading: "The accounts close",
    plain:
      "Every account opened for this trade is closed and its refundable deposit returned. Nothing is left holding anything.",
    result: "Secure trade accounts closed. Deposits refunded.",
    evidence: "Both vaults closed, then the settlement record itself.",
  },
] as const;

export function GuidedDemo({ settlementId }: { readonly settlementId: string }) {
  const [index, setIndex] = useState(0);
  const [outcomes, setOutcomes] = useState<Record<string, Outcome>>({});
  const [running, setRunning] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);

  const step = STEPS[index];
  const finished =
    index >= STEPS.length - 1 && outcomes[STEPS[STEPS.length - 1].id] === "ok";

  const run = useCallback(async () => {
    if (running) return;
    setRunning(true);
    const adapter = getAdapter();

    if (step.kind === "refusal") {
      // The refusal is a real adapter call that really fails, not a scripted
      // pause: the demo shows the rejection path being taken.
      const result = await adapter.attemptUnderpayment(settlementId);
      if (!result.ok) {
        setRefusal(result.error.message);
        setOutcomes((o) => ({ ...o, [step.id]: "rejected" }));
      }
    } else {
      setOutcomes((o) => ({ ...o, [step.id]: "ok" }));
    }

    setRunning(false);
  }, [running, step, settlementId]);

  const outcome = outcomes[step.id] ?? "pending";
  const canAdvance = outcome !== "pending";

  return (
    <div className="stack-6">
      {/* Progress, as a plain count rather than a chart. */}
      <div className="row row--between row--wrap">
        <p className="label-caps">
          Step {index + 1} of {STEPS.length}
        </p>
        <Badge tone="neutral">Demo data · nothing touches a blockchain</Badge>
      </div>

      <Card variant={step.kind === "refusal" ? "default" : "default"}>
        <div className="stack-5">
          <div className="stack">
            <h2 className="heading">{step.heading}</h2>
            <p className="lede">{step.plain}</p>
          </div>

          {outcome === "pending" ? (
            <Button variant="primary" size="lg" onClick={run} busy={running}>
              {step.kind === "refusal" ? "Attempt the underpayment" : "Run this step"}
            </Button>
          ) : null}

          {outcome === "ok" ? (
            <Note tone="info" role="status">
              {step.result}
            </Note>
          ) : null}

          {outcome === "rejected" ? (
            <Note tone="critical" role="alert">
              <strong>{refusal ?? step.result}</strong>
              <p style={{ marginTop: "var(--space-2)" }}>
                This is the protection working. The bonds stayed with the seller and the
                buyer&rsquo;s reserved funds were untouched.
              </p>
            </Note>
          ) : null}

          {outcome !== "pending" && step.evidence ? (
            <Disclosure summary="Advanced evidence">
              <p className="body-secondary">{step.evidence}</p>
            </Disclosure>
          ) : null}

          <div className="form-actions">
            {index < STEPS.length - 1 ? (
              <Button
                variant="primary"
                onClick={() => setIndex((i) => i + 1)}
                disabled={!canAdvance}
              >
                Next step
              </Button>
            ) : (
              <Link
                href={`/settlements/${settlementId}/receipt`}
                className={`btn btn--primary btn--lg${canAdvance ? "" : " btn--disabled"}`}
                aria-disabled={!canAdvance}
                onClick={(e) => {
                  if (!canAdvance) e.preventDefault();
                }}
              >
                See the receipt
              </Link>
            )}
            {index > 0 ? (
              <Button variant="quiet" onClick={() => setIndex((i) => i - 1)}>
                Back
              </Button>
            ) : null}
          </div>
        </div>
      </Card>

      {/* A quiet map of where we are, so nobody loses the thread. */}
      <Card>
        <div className="stack">
          <h3 className="subheading">The whole story</h3>
          <ol className="timeline" style={{ marginTop: "var(--space-4)" }}>
            {STEPS.map((s, i) => {
              const state =
                outcomes[s.id] === "rejected"
                  ? "failed"
                  : outcomes[s.id] === "ok"
                    ? "done"
                    : i === index
                      ? "active"
                      : "pending";
              return (
                <li key={s.id} className="timeline__item" data-state={state}>
                  <span className="timeline__marker" aria-hidden="true">
                    {state === "done"
                      ? "✓"
                      : state === "failed"
                        ? "✕"
                        : state === "active"
                          ? "•"
                          : ""}
                  </span>
                  <div>
                    <p className="timeline__title">{s.heading}</p>
                  </div>
                </li>
              );
            })}
          </ol>
        </div>
      </Card>

      {finished ? (
        <Note tone="info" role="status">
          That is the whole journey: created, checked, confirmed, reserved, an
          underpayment refused, exchanged, returned and closed.
        </Note>
      ) : null}
    </div>
  );
}
