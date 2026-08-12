import type { DataSource } from "@/lib/domain";

/**
 * Says where a value came from. Rendered next to anything a user might
 * otherwise assume is real — there is no unlabelled state in this product.
 */
export function SourceLabel({ source }: { readonly source: DataSource }) {
  const live = source === "localnet";
  return (
    <span className={`source${live ? " source--live" : ""}`}>
      {live ? "Local validator" : "Demo data"}
    </span>
  );
}
