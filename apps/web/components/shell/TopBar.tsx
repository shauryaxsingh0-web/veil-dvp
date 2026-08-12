"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useState } from "react";
import { GlobalSearch } from "@/components/shell/GlobalSearch";
import type { NetworkStatus } from "@/lib/adapter/types";

const LINKS = [
  { href: "/", label: "Home" },
  { href: "/market", label: "Market" },
  { href: "/settlements", label: "Settlements" },
  { href: "/assets", label: "My assets" },
  { href: "/how-it-works", label: "How it works" },
] as const;

/**
 * The application shell.
 *
 * Five destinations and a search field. Compliance and the technical evidence
 * are deliberately NOT here — they are reached from the settlement they belong
 * to, which is where someone actually wants them.
 */
export function TopBar({ network }: { readonly network: NetworkStatus }) {
  const pathname = usePathname();
  const [open, setOpen] = useState(false);

  const isCurrent = (href: string) =>
    href === "/" ? pathname === "/" : pathname.startsWith(href);

  return (
    <header className="topbar">
      <div className="topbar__inner">
        <Link href="/" className="brand" onClick={() => setOpen(false)}>
          <span className="brand__mark" aria-hidden="true">
            V
          </span>
          <span>Veil</span>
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

        <GlobalSearch variant="desktop" />

        <div className="topbar__end">
          <NetworkIndicator network={network} />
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

      {/* On a phone the search field sits under the header rather than inside
          it, where it would be too narrow to type into. */}
      <GlobalSearch variant="mobile" />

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
