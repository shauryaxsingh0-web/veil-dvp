import type { ReactNode } from "react";

type NoteTone = "info" | "caution" | "critical";

const ICON: Record<NoteTone, ReactNode> = {
  info: (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <circle cx="8" cy="8" r="6.5" stroke="currentColor" strokeWidth="1.4" />
      <path
        d="M8 7.2v4M8 5.1v.9"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
    </svg>
  ),
  caution: (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M8 2.2 14.4 13H1.6L8 2.2Z"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
      <path
        d="M8 6.4v3.1M8 11.2v.6"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
    </svg>
  ),
  critical: (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <circle cx="8" cy="8" r="6.5" stroke="currentColor" strokeWidth="1.4" />
      <path
        d="m5.8 5.8 4.4 4.4M10.2 5.8l-4.4 4.4"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
    </svg>
  ),
};

export function Note({
  tone = "info",
  children,
  role,
}: {
  readonly tone?: NoteTone;
  readonly children: ReactNode;
  /** `alert` for anything the user must notice immediately. */
  readonly role?: "alert" | "status";
}) {
  return (
    <div className={`note note--${tone}`} role={role}>
      <span className="note__icon">{ICON[tone]}</span>
      <div>{children}</div>
    </div>
  );
}
