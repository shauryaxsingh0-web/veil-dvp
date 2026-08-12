import type { Metadata } from "next";
import { GuidedDemo } from "./GuidedDemo";
import { Note } from "@/components/ui/Note";
import { getAdapter } from "@/lib/adapter";

export const metadata: Metadata = { title: "Guided demo" };
export const dynamic = "force-dynamic";

export default async function DemoPage() {
  const settlements = await getAdapter().listSettlements();
  // The completed demo settlement, so the receipt at the end is a real page in
  // this application rather than a mock-up of one.
  const target = settlements.find((s) => s.state === "closed") ?? settlements[0];

  return (
    <div className="page page--narrow stack-6">
      <div className="stack">
        <h1 className="title">A settlement, start to finish</h1>
        <p className="lede">
          Nine steps showing how an asset and a payment change hands safely — including
          what happens when someone tries to pay less than they agreed.
        </p>
      </div>

      <Note tone="caution">
        Everything in this walkthrough is demonstration data. No blockchain is contacted
        and no transaction signatures exist. The figures mirror a real settlement that was
        executed and measured against a local validator.
      </Note>

      {target ? (
        <GuidedDemo settlementId={target.id} />
      ) : (
        <Note tone="critical">The demonstration data could not be loaded.</Note>
      )}
    </div>
  );
}
