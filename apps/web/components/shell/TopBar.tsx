"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useState } from "react";
import type { NetworkStatus } from "@/lib/adapter/types";

const LINKS = [
  { href: "/", label: "Overview" },
  { href: "/devnet", label: "Live devnet" },
  { href: "/settlements", label: "Settlements" },
  { href: "/how-it-works", label: "How it works" },
  { href: "/demo", label: "Run guided demo" },
] as const;

/**
 * The application shell.
 *
 * One narrow settlement journey. Discovery, portfolio management and a
 * connect-only wallet would make this prototype look more complete than it is,
 * so none of them appears in the release navigation.
 */
export function TopBar({ network }: { readonly network: NetworkStatus }) {
  const pathname = usePathname();
  const [open, setOpen] = useState(false);
  const isDevnet = pathname.startsWith("/devnet");
  const primaryAction = isDevnet
    ? { href: "/how-it-works", label: "View architecture" }
    : { href: "/settlements/new", label: "Create settlement" };
  const activeNetwork: NetworkStatus = isDevnet
    ? {
        label: "Solana devnet",
        kind: "public-cluster",
        connected: true,
        note: "This workspace reads from devnet and sends only wallet-approved test transactions.",
        paused: false,
      }
    : network;

  const isCurrent = (href: string) =>
    href === "/" ? pathname === "/" : pathname.startsWith(href);

  return (
    <header className="topbar">
      <div className="topbar__inner">
        <Link href="/" className="brand" onClick={() => setOpen(false)}>
          <span className="brand__mark" aria-hidden="true">
            V
          </span>
          <span>Viel DVP</span>
        </Link>

        <nav className="nav nav--desktop" aria-label="Main">
          {LINKS.map((link) => (
            <Link
              key={link.href}
              href={link.href}
              className="nav__link"
              aria-current={isCurrent(link.href) ? "page" : undefined}
            >
              {link.label}
            </Link>
          ))}
        </nav>

        <div className="topbar__end">
          <Link
            href={primaryAction.href}
            className="btn btn--primary topbar__create topbar__create--desktop"
          >
            {primaryAction.label}
          </Link>
          <NetworkIndicator network={activeNetwork} />
          <button
            type="button"
            className="btn btn--quiet nav__toggle"
            aria-expanded={open}
            aria-controls="mobile-nav"
            onClick={() => setOpen((v) => !v)}
          >
            {open ? "Close" : "Menu"}
          </button>
        </div>
      </div>

      <nav id="mobile-nav" className="nav nav--mobile" data-open={open} aria-label="Main">
        {LINKS.map((link) => (
          <Link
            key={link.href}
            href={link.href}
            className="nav__link"
            aria-current={isCurrent(link.href) ? "page" : undefined}
            // Closes as part of the navigation itself rather than in an effect
            // reacting to the route having already changed.
            onClick={() => setOpen(false)}
          >
            {link.label}
          </Link>
        ))}
        <Link
          href={primaryAction.href}
          className="btn btn--primary topbar__create"
          onClick={() => setOpen(false)}
        >
          {primaryAction.label}
        </Link>
      </nav>
    </header>
  );
}

function NetworkIndicator({ network }: { readonly network: NetworkStatus }) {
  const tone =
    network.kind === "demo" ? "neutral" : network.connected ? "positive" : "caution";
  return (
    <span className={`badge badge--${tone}`} title={network.note}>
      <span className="badge__dot" aria-hidden="true" />
      {network.label}
      <span className="sr-only">. {network.note}</span>
    </span>
  );
}
