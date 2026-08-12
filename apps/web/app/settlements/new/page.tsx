import type { Metadata } from "next";
import { CreateSettlementFlow } from "./CreateSettlementFlow";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";

export const metadata: Metadata = { title: "Create settlement" };
export const dynamic = "force-dynamic";

export default async function NewSettlementPage() {
  const assets = await getAdapter().listAssets();

  return (
    <div className="page page--narrow stack-6">
      <div className="stack">
        <h1 className="title">Create settlement</h1>
        <p className="lede">
          Four short steps. Nothing moves until both sides have agreed.
        </p>
      </div>
      <Note tone="caution">
        This is a simulated frontend. Creating a settlement here does not connect a wallet
        or send a Solana transaction.
      </Note>
      <CreateSettlementFlow assets={assets} />
    </div>
  );
}
