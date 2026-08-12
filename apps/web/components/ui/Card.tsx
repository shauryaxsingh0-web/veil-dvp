import type { ReactNode } from "react";

interface CardProps {
  readonly children: ReactNode;
  readonly variant?: "default" | "accent";
  readonly raised?: boolean;
  readonly flush?: boolean;
  readonly className?: string;
  readonly as?: "div" | "section" | "article";
}

export function Card({
  children,
  variant = "default",
  raised = false,
  flush = false,
  className,
  as: Tag = "div",
}: CardProps) {
  const classes = [
    "card",
    variant === "accent" ? "card--accent" : "",
    raised ? "card--raised" : "",
    flush ? "card--flush" : "",
    className ?? "",
  ]
    .filter(Boolean)
    .join(" ");
  return <Tag className={classes}>{children}</Tag>;
}
