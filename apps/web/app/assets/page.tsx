import type { Metadata } from "next";
import Link from "next/link";
import { Badge } from "@/components/ui/Badge";
import { Card } from "@/components/ui/Card";
import { EmptyState } from "@/components/ui/EmptyState";
import { Note } from "@/components/ui/Note";
import { ProtectedCashBalance } from "./ProtectedCashBalance";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { getAdapter } from "@/lib/adapter";
import { ELIGIBILITY_LABEL } from "@/lib/domain";
import { formatAmount } from "@/lib/format";

export const metadata: Metadata = { title: "Demo holdings" };
export const dynamic = "force-dynamic";

/**
 * Holdings, split by what can actually be done with them.
 *
 * Deliberately no market value, yield, return or profit. This product has no
 * price feed, and inventing one would be exactly the fake financial data the
 * brief rules out. What is shown is what the protocol knows: quantities, and
 * whether they are free.
 */
export default async function AssetsPage() {
  const portfolio = await getAdapter().portfolio();
  const hasHoldings = portfolio.holdings.length > 0;

  return (
    <div className="page stack-6">
      <div className="stack">
        <p className="label-caps">Demo workspace</p>
        <h1 className="title">Simulated holdings</h1>
        <p className="lede">Mock balances used only to explain the settlement journey.</p>
      </div>

      <section className="stack-5" aria-labelledby="bonds">
        <div className="section-head">
          <h2 id="bonds" className="heading">
            Bonds
          </h2>
          <SourceLabel source={portfolio.source} />
        </div>

        {!hasHoldings ? (
          <Card>
            <EmptyState
              title="You do not hold any bonds"
              action={
                <Link href="/settlements/new" className="btn btn--primary">
                  Create settlement
                </Link>
              }
            >
              Bonds you buy through a settlement will appear here once the exchange
              completes.
            </EmptyState>
          </Card>
        ) : (
          <Card flush>
            <div className="table-wrap">
              <table className="table">
                <caption className="sr-only">Bonds held</caption>
                <thead>
                  <tr>
                    <th scope="col">Bond</th>
                    <th scope="col">Issuer</th>
                    <th scope="col" className="table__numeric">
                      Coupon
                    </th>
                    <th scope="col">Maturity</th>
                    <th scope="col" className="table__numeric">
                      Available
                    </th>
                    <th scope="col" className="table__numeric">
                      Reserved
                    </th>
                    <th scope="col" className="table__numeric">
                      Pending receipt
                    </th>
                    <th scope="col">Eligibility</th>
                  </tr>
                </thead>
                <tbody>
                  {portfolio.holdings.map((holding) => (
                    <tr key={holding.bond.id}>
                      <td className="table__primary">{holding.bond.name}</td>
                      <td>{holding.bond.issuer}</td>
                      <td className="table__numeric">
                        {holding.bond.couponPercent.toFixed(3)}%
                      </td>
                      <td>{holding.bond.maturity}</td>
                      <td className="table__numeric">
                        {holding.available.base.toString()}
                      </td>
                      <td className="table__numeric">
                        {holding.reserved.base.toString()}
                      </td>
                      <td className="table__numeric">
                        {holding.pendingReceipt.base.toString()}
                      </td>
                      <td>
                        <Badge
                          tone={
                            holding.yourEligibility === "approved"
                              ? "positive"
                              : "caution"
                          }
                        >
                          {ELIGIBILITY_LABEL[holding.yourEligibility]}
                        </Badge>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>

            <div className="cards-fallback rows">
              {portfolio.holdings.map((holding) => (
                <div key={holding.bond.id} className="rows__item">
                  <div className="rows__main">
                    <p className="rows__title">{holding.bond.name}</p>
                    <p className="rows__sub">
                      {holding.bond.issuer} · {holding.bond.couponPercent.toFixed(3)}% ·{" "}
                      {holding.bond.maturity}
                    </p>
                    <p className="meta">
                      {holding.available.base.toString()} available ·{" "}
                      {holding.reserved.base.toString()} reserved ·{" "}
                      {holding.pendingReceipt.base.toString()} pending
                    </p>
                  </div>
                </div>
              ))}
            </div>
          </Card>
        )}

        <Note tone="info">
          <strong>Reserved</strong> means committed to a settlement that has not completed
          — it cannot be sold twice. <strong>Pending receipt</strong> is a bond you are
          buying whose exchange has not happened yet.
        </Note>
      </section>

      <section className="stack-5" aria-labelledby="cash">
        <h2 id="cash" className="heading">
          Settlement cash
        </h2>
        {portfolio.cash.length === 0 ? (
          <Card>
            <EmptyState title="No settlement cash">
              Cash you hold for settling trades will appear here.
            </EmptyState>
          </Card>
        ) : (
          <div className="tiles">
            {portfolio.cash.map((position) => (
              <Card key={position.asset.mint}>
                <div className="stack">
                  <p className="label-caps">{position.asset.name}</p>
                  <dl className="datalist" style={{ marginTop: "var(--space-3)" }}>
                    <div className="datalist__row">
                      <dt className="datalist__key">Available</dt>
                      <dd className="datalist__value numeric">
                        {formatAmount(position.available)}
                      </dd>
                    </div>
                    <div className="datalist__row">
                      <dt className="datalist__key">Reserved</dt>
                      <dd className="datalist__value numeric">
                        {formatAmount(position.reserved)}
                      </dd>
                    </div>
                    <div className="datalist__row">
                      <dt className="datalist__key">Protected balance</dt>
                      <dd className="datalist__value">
                        <ProtectedCashBalance />
                      </dd>
                    </div>
                  </dl>
                </div>
              </Card>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
