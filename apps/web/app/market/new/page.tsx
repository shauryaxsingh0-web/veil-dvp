import type { Metadata } from "next";
import { ListBondsForm } from "./ListBondsForm";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";

export const metadata: Metadata = { title: "List bonds for sale" };
export const dynamic = "force-dynamic";

export default async function NewListingPage() {
  const bonds = await getAdapter().listBonds();

  return (
    <div className="page page--narrow stack-6">
      <div className="stack">
        <h1 className="title">List bonds for sale</h1>
        <p className="lede">
          Tell approved institutions what you hold and would sell. You agree the payment
          privately with whoever responds.
        </p>
      </div>

      <Note tone="info">
        A listing is a discovery record held by this application. It is{" "}
        <strong>not</strong> submitted to a blockchain and moves nothing. Your bonds stay
        exactly where they are until a settlement is created.
      </Note>

      <ListBondsForm bonds={bonds} />
    </div>
  );
}
