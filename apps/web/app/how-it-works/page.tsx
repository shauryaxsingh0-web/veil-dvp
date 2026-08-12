import type { Metadata } from "next";
import { Card } from "@/components/ui/Card";
import { DataList, DataRow } from "@/components/ui/DataList";
import { Disclosure } from "@/components/ui/Disclosure";
import { Note } from "@/components/ui/Note";
import { loadSettlementEvidence } from "@/lib/evidence";

export const metadata: Metadata = { title: "How Veil protects the trade" };
export const dynamic = "force-dynamic";

/**
 * Six plain sentences, each with its technical evidence folded away behind it.
 *
 * The measured figures come from the real validator run recorded in
 * `artifacts/m4-integrated-settlement.json`, not from prose typed here — so
 * this page cannot claim something the protocol stopped doing.
 */
const PROTECTIONS = [
  {
    id: "atomic",
    headline: "Both sides or neither side",
    plain:
      "The asset and the payment move in the same instant. There is no moment where one has moved and the other has not.",
    detail:
      "Both transfers are made from a single Solana instruction. Solana commits a transaction as a whole: if any part of it fails, every account write is discarded. Not reversed afterwards — never written at all.",
    invariant: "INV-01 Atomicity",
  },
  {
    id: "exact",
    headline: "The exact payment is verified",
    plain:
      "The program checks that the amount paid is exactly the amount agreed — without ever learning what that amount is.",
    detail:
      "When the settlement is created, the agreed price is committed to as an encrypted value that is fixed inside the signed terms. At exchange time a zero-knowledge proof ties that commitment to the payment actually being made. Paying less produces a proof that does not match, and the exchange is refused with the balances untouched.",
    invariant: "INV-22 Exact confidential payment binding",
  },
  {
    id: "private",
    headline: "Payment amounts stay protected",
    plain: "The price is never written down in public. Only the two parties can read it.",
    detail:
      "The payment is encrypted under a key the buyer holds. The program can move the funds but cannot read them; it holds no key material at all, so there is nothing to steal from it or subpoena out of it. What remains public is listed honestly in the project's privacy model: the parties, the assets, the timing, and the whole asset leg.",
    invariant: "docs/PRIVACY_MODEL.md",
  },
  {
    id: "eligible",
    headline: "Only approved participants can receive the asset",
    plain:
      "The check lives on the asset itself, so it applies to every transfer — not only the ones that go through this application.",
    detail:
      "The asset is a Token-2022 mint carrying a transfer hook. Token-2022 calls that hook on every single transfer and honours a refusal. The hook can veto; it can never move tokens. Sending the asset directly, outside Veil entirely, is checked identically.",
    invariant: "INV-05, INV-16 Non-bypassability",
  },
  {
    id: "replay",
    headline: "Completed trades cannot be reused",
    plain: "Once a settlement has completed, submitting it again does nothing.",
    detail:
      "Two independent barriers. The settlement's status machine has terminal states that nothing leaves, and separately the confidential balance it spent no longer exists, so the proofs that authorised it no longer describe reality.",
    invariant: "INV-06 Single execution",
  },
  {
    id: "recovery",
    headline: "Unused funds are returned",
    plain:
      "Anything reserved but not spent goes back to the buyer, and every account opened for the trade is closed and its deposit refunded.",
    detail:
      "Expiry is deliberately separated from moving money: marking a settlement expired moves no tokens at all, so it can never be blocked by a policy, a missing approval, or an unavailable administrator. Recovering the reserved funds needs only the buyer.",
    invariant: "INV-19 Safe terminal path",
  },
] as const;

export default async function SecurityPage() {
  const evidence = await loadSettlementEvidence();

  return (
    <div className="page page--narrow stack-7">
      <div className="stack">
        <h1 className="title">How Veil protects the trade</h1>
        <p className="lede">
          Six things the program enforces, in plain language. The technical evidence for
          each is folded away underneath it.
        </p>
      </div>

      <div className="stack-5">
        {PROTECTIONS.map((protection) => (
          <Card key={protection.id}>
            <div className="stack">
              <h2 className="subheading">{protection.headline}</h2>
              <p>{protection.plain}</p>
            </div>
            <div style={{ marginTop: "var(--space-4)" }}>
              <Disclosure summary="How this works">
                <div className="stack">
                  <p className="body-secondary">{protection.detail}</p>
                  <p className="meta">Reference: {protection.invariant}</p>
                </div>
              </Disclosure>
            </div>
          </Card>
        ))}
      </div>

      <section className="stack-5">
        <h2 className="heading">Protocol proof</h2>
        <p className="body-secondary">
          Separate from the simulated frontend, these measurements come from real Veil
          programs executing a complete confidential settlement on an isolated Solana
          validator.
        </p>
        {evidence ? (
          <Card>
            <div className="stack-5">
              <p className="body-secondary">
                Every claim below either held in that run or the verification failed.
              </p>
              <DataList>
                <DataRow label="Claims checked">
                  <span className="numeric">
                    {evidence.claims.filter((c) => c.holds).length} of{" "}
                    {evidence.claims.length} held
                  </span>
                </DataRow>
                <DataRow label="Exchange transaction">
                  <span className="numeric">{evidence.settleBytes} bytes</span>
                  <p className="meta">
                    Against Solana&rsquo;s {evidence.packetLimit}-byte limit for a single
                    transaction.
                  </p>
                </DataRow>
                <DataRow label="Exchange compute cost">
                  <span className="numeric">
                    {evidence.settleComputeUnits.toLocaleString("en-GB")} units
                  </span>
                  <p className="meta">
                    Compute units are Solana&rsquo;s measure of work. This figure varies
                    between runs of identical code because deriving account addresses can
                    take a different number of attempts.
                  </p>
                </DataRow>
                <DataRow label="Returning unused funds">
                  <span className="numeric">
                    {evidence.withdrawBytes} bytes ·{" "}
                    {evidence.withdrawComputeUnits.toLocaleString("en-GB")} units
                  </span>
                </DataRow>
                <DataRow label="Deposits refunded">
                  <span className="numeric">
                    {(evidence.rentRecoveredLamports / 1_000_000_000).toFixed(4)} SOL
                  </span>
                  <p className="meta">
                    Every account opened for the trade was closed and its refundable
                    storage deposit returned.
                  </p>
                </DataRow>
              </DataList>

              <Disclosure summary="Every checked claim">
                <ul className="stack" style={{ margin: 0, paddingLeft: "1.25rem" }}>
                  {evidence.claims.map((claim) => (
                    <li key={claim.id}>
                      <span aria-hidden="true">{claim.holds ? "✓" : "✕"}</span>{" "}
                      <span className="mono">{claim.id}</span>
                    </li>
                  ))}
                </ul>
              </Disclosure>
            </div>
          </Card>
        ) : (
          <Card>
            <p className="body-secondary">
              The measured evidence file is not available in this checkout. Run{" "}
              <span className="mono">bash scripts/verify.sh --full</span> from the
              repository root to produce it. No figures are shown here rather than
              estimated ones.
            </p>
          </Card>
        )}
      </section>

      <Note tone="caution">
        <strong>Veil is an unaudited predeployment prototype.</strong> It is not currently
        intended for real assets or real money. No independent security audit has been
        carried out, and passing the checks above is not the same as being audited.
      </Note>
    </div>
  );
}
