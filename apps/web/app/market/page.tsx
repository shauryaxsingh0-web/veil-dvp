import type { Metadata } from "next";
import Link from "next/link";
import { MarketView } from "./MarketView";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";

export const metadata: Metadata = { title: "Market" };
export const dynamic = "force-dynamic";

export default async function MarketPage({
  searchParams,
}: {
  searchParams: Promise<{ q?: string; tab?: string }>;
}) {
  const { q, tab } = await searchParams;
  const adapter = getAdapter();
  const [listings, requests, now] = await Promise.all([
    adapter.listSellListings(),
    adapter.listBuyRequests(),
    adapter.now(),
  ]);

  return (
    <div className="page stack-6">
      <div className="section-head">
        <div className="stack">
          <h1 className="title">Market</h1>
          <p className="lede">
            Bonds institutions are offering, and bonds they are looking for.
          </p>
        </div>
        <div className="hero-actions">
          <Link href="/market/new" className="btn btn--primary">
            List bonds for sale
          </Link>
          <Link href="/market/request" className="btn btn--secondary">
            Post request to buy
          </Link>
        </div>
      </div>

      <Note tone="info">
        This is a noticeboard, not an exchange. Nothing here is a price and nothing
        executes — the two sides agree payment privately, then settle. Discovery records
        are held by this application and are <strong>not</strong> on a blockchain.
      </Note>

      <MarketView
        listings={listings}
        requests={requests}
        now={now}
        initialQuery={q ?? ""}
        initialTab={tab}
      />
    </div>
  );
}
