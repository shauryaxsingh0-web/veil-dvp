import type { ReactNode } from "react";

/**
 * The "detailed on demand" half of the product rule.
 *
 * Native `<details>`: it works before hydration, is keyboard operable and
 * correctly announced without a single ARIA attribute, and cannot get out of
 * sync with its own open state.
 */
export function Disclosure({
  summary,
  children,
  defaultOpen = false,
}: {
  readonly summary: string;
  readonly children: ReactNode;
  readonly defaultOpen?: boolean;
}) {
  return (
    <details className="disclosure" open={defaultOpen}>
      <summary className="disclosure__summary">
        <svg
          className="disclosure__chevron"
          width="12"
          height="12"
          viewBox="0 0 12 12"
          aria-hidden="true"
          fill="none"
        >
          <path
            d="M4.5 2.5 8 6l-3.5 3.5"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
        {summary}
      </summary>
      <div className="disclosure__body">{children}</div>
    </details>
  );
}
