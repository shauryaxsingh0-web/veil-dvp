import type { ReactNode } from "react";

export function DataList({ children }: { readonly children: ReactNode }) {
  return <dl className="datalist">{children}</dl>;
}

export function DataRow({
  label,
  children,
}: {
  readonly label: string;
  readonly children: ReactNode;
}) {
  return (
    <div className="datalist__row">
      <dt className="datalist__key">{label}</dt>
      <dd className="datalist__value">{children}</dd>
    </div>
  );
}
