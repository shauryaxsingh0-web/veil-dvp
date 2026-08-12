import type { Metadata } from "next";
import { PostRequestForm } from "./PostRequestForm";
import { Note } from "@/components/ui/Note";

export const metadata: Metadata = { title: "Post request to buy" };

export default function NewRequestPage() {
  return (
    <div className="page page--narrow stack-6">
      <div className="stack">
        <h1 className="title">Post request to buy</h1>
        <p className="lede">
          Describe what you are looking for. Holders who match it can offer to sell, and
          you agree the payment privately.
        </p>
      </div>

      <Note tone="info">
        A request is a discovery record held by this application. It is{" "}
        <strong>not</strong> submitted to a blockchain, commits you to nothing, and
        reserves no funds.
      </Note>

      <PostRequestForm />
    </div>
  );
}
