import { Badge } from "@/components/ui/Badge";
import { DataList, DataRow } from "@/components/ui/DataList";
import { Disclosure } from "@/components/ui/Disclosure";
import type { AdvancedDetails as Advanced } from "@/lib/domain";
import { formatLamports } from "@/lib/format";

/**
 * Everything cryptographic and Solana-specific, collapsed by default.
 *
 * Nothing here is needed to operate the product. It exists so a reviewer can
 * check the claims the plain-language screens make, rather than trust them —
 * and every technical term carries its own one-line explanation, because an
 * unexplained abbreviation is just noise.
 */
export function AdvancedDetails({ advanced }: { readonly advanced: Advanced }) {
  return (
    <Disclosure summary="Advanced details">
      <div className="stack-6">
        <section className="stack">
          <h3 className="subheading">Security checks</h3>
          <p className="meta">
            What the program enforced. Each maps to a numbered invariant in the
            project&rsquo;s security documentation.
          </p>
          <div style={{ marginTop: "var(--space-3)" }}>
            {advanced.securityChecks.map((check) => (
              <div className="check" key={check.id}>
                <span className="check__icon" aria-hidden="true">
                  {check.passed ? "✓" : "✕"}
                </span>
                <div className="check__main">
                  <p className="check__title">{check.claim}</p>
                  {check.invariant ? <p className="meta">{check.invariant}</p> : null}
                </div>
                <Badge tone={check.passed ? "positive" : "critical"}>
                  {check.passed ? "Passed" : "Failed"}
                </Badge>
              </div>
            ))}
          </div>
        </section>

        <section className="stack">
          <h3 className="subheading">Privacy verifications</h3>
          <p className="meta">
            Zero-knowledge proofs — mathematical checks that confirm a statement without
            revealing the numbers behind it. Each was verified on chain before the
            exchange, then closed and its deposit refunded.
          </p>
          <div style={{ marginTop: "var(--space-3)" }}>
            {advanced.privacyVerifications.map((pv) => (
              <div className="check" key={pv.id}>
                <span className="check__icon" aria-hidden="true">
                  {pv.status === "pending" ? "•" : "✓"}
                </span>
                <div className="check__main">
                  <p className="check__title">{pv.purpose}</p>
                  <p className="meta mono">{pv.technicalName}</p>
                </div>
                <Badge tone={pv.status === "pending" ? "neutral" : "positive"}>
                  {pv.status === "closed" ? "Verified and closed" : "Verified"}
                </Badge>
              </div>
            ))}
          </div>
        </section>

        <section className="stack">
          <h3 className="subheading">Accounts and programs</h3>
          <DataList>
            <DataRow label="Settlement program">
              <span className="address">{advanced.settlementProgramId}</span>
              <p className="meta">
                The on-chain program that holds the assets and performs the exchange.
              </p>
            </DataRow>
            <DataRow label="Participant checks program">
              <span className="address">{advanced.participantProgramId}</span>
              <p className="meta">
                Runs on every transfer of the asset and can refuse one.
              </p>
            </DataRow>
            <DataRow label="Trade fingerprint">
              <span className="address">{advanced.tradeFingerprint}</span>
              <p className="meta">
                A hash of every agreed term. If any term changed, this would change too,
                and the exchange would be refused.
              </p>
            </DataRow>
            <DataRow label="Settlement record">
              <span className="address">{advanced.accounts.settlementRecord}</span>
            </DataRow>
            <DataRow label="Secure asset account">
              <span className="address">{advanced.accounts.secureAssetAccount}</span>
              <p className="meta">
                Holds the asset during the trade. Controlled by the program, not by either
                party.
              </p>
            </DataRow>
            <DataRow label="Secure payment account">
              <span className="address">{advanced.accounts.securePaymentAccount}</span>
            </DataRow>
          </DataList>
        </section>

        <section className="stack">
          <h3 className="subheading">Transactions</h3>
          {advanced.transactions.length === 0 ? (
            <p className="body-secondary">
              No transactions were submitted. This settlement was simulated, so there is
              no signature to show — a real one would list every confirmed transaction
              here with its size and compute cost.
            </p>
          ) : (
            <DataList>
              {advanced.transactions.map((tx) => (
                <DataRow key={tx.signature} label={tx.step}>
                  <span className="address">{tx.signature}</span>
                  <p className="meta">
                    {tx.sizeBytes ? `${tx.sizeBytes} bytes` : null}
                    {tx.sizeBytes && tx.computeUnits ? " · " : null}
                    {tx.computeUnits
                      ? `${tx.computeUnits.toLocaleString("en-GB")} compute units`
                      : null}
                  </p>
                </DataRow>
              ))}
            </DataList>
          )}
        </section>

        {advanced.rent ? (
          <section className="stack">
            <h3 className="subheading">Account deposits</h3>
            <p className="meta">
              Solana charges a refundable deposit for the storage an account uses. Closing
              the account returns it.
            </p>
            <DataList>
              <DataRow label="Deposited">
                {formatLamports(advanced.rent.fundedLamports)}
              </DataRow>
              <DataRow label="Refunded">
                {formatLamports(advanced.rent.recoveredLamports)}
              </DataRow>
            </DataList>
          </section>
        ) : null}
      </div>
    </Disclosure>
  );
}
