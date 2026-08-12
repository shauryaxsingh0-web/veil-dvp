import type { Metadata } from "next";
import { SettlementsView } from "./SettlementsView";
import { getAdapter } from "@/lib/adapter";

export const metadata: Metadata = { title: "Settlements" };
export const dynamic = "force-dynamic";

export default async function SettlementsPage({
  searchParams,
}: {
  // Next 16: search params arrive as a Promise.
  searchParams: Promise<{ tab?: string }>;
}) {
  const { tab } = await searchParams;
  const adapter = getAdapter();
  const [settlements, now] = await Promise.all([
    adapter.listSettlements(),
    adapter.now(),
  ]);

  return (
    <div className="page stack-6">
      <div className="stack">
        <h1 className="title">Settlements</h1>
        <p className="lede">
          Everything you are trading, and everything you have traded.
        </p>
      </div>
      <SettlementsView settlements={settlements} now={now} initialTab={tab} />
    </div>
  );
}
