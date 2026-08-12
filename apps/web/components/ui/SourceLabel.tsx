import type { DataSource } from "@/lib/domain";

const LABEL: Record<DataSource, string> = {
  demo: "Simulated data",
  "local-validator": "Local validator",
  "public-cluster": "Public network",
};

/**
 * Says where a value came from. Rendered next to anything a user might
 * otherwise assume is real — there is no unlabelled state in this product.
 */
export function SourceLabel({ source }: { readonly source: DataSource }) {
  const live = source !== "demo";
  return <span className={`source${live ? " source--live" : ""}`}>{LABEL[source]}</span>;
}
