"use client";

import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState } from "react";
import { getAdapter } from "@/lib/adapter";
import type { SearchResult } from "@/lib/domain";

const KIND_LABEL: Record<SearchResult["kind"], string> = {
  bond: "Bond",
  sell: "For sale",
  buy: "Wanted",
  settlement: "Settlement",
  page: "Page",
};

/**
 * Global search.
 *
 * A combobox, keyboard-first: type to filter, arrows to move, Enter to open,
 * Escape to dismiss. Every result links to a route that exists.
 *
 * **No confidential value ever enters this index.** The adapter builds results
 * from names, issuers, identifiers, references and quantities only — never from
 * a payment amount. That is enforced where the results are built, not here,
 * because a filter applied at the last moment is a filter that can be forgotten.
 */
export function GlobalSearch({
  variant = "desktop",
}: {
  readonly variant?: "desktop" | "mobile";
}) {
  const router = useRouter();
  const listId = useId();
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<readonly SearchResult[]>([]);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const containerRef = useRef<HTMLDivElement>(null);

  // Only the async completion writes state. A short query needs no clear-down
  // because the panel is hidden below two characters, so stale results are
  // never visible — and clearing synchronously here would cascade a render.
  useEffect(() => {
    let cancelled = false;
    if (query.trim().length < 2) return;
    getAdapter()
      .search(query)
      .then((r) => {
        if (!cancelled) {
          setResults(r);
          setActive(0);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [query]);

  // Dismiss on an outside click, so the panel never strands the page.
  useEffect(() => {
    function onPointerDown(event: MouseEvent) {
      if (!containerRef.current?.contains(event.target as Node)) setOpen(false);
    }
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, []);

  function go(result: SearchResult) {
    setOpen(false);
    setQuery("");
    router.push(result.href);
  }

  function onKeyDown(event: React.KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Escape") {
      setOpen(false);
      event.currentTarget.blur();
      return;
    }
    if (!open || results.length === 0) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive((i) => (i + 1) % results.length);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive((i) => (i - 1 + results.length) % results.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const chosen = results[active];
      if (chosen) go(chosen);
    }
  }

  const showPanel = open && query.trim().length >= 2;

  return (
    <div className={`search search--${variant}`} ref={containerRef}>
      <svg
        className="search__icon"
        width="15"
        height="15"
        viewBox="0 0 16 16"
        fill="none"
        aria-hidden="true"
      >
        <circle cx="7" cy="7" r="4.6" stroke="currentColor" strokeWidth="1.5" />
        <path
          d="m10.6 10.6 3 3"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
        />
      </svg>
      <input
        className="search__input"
        type="search"
        role="combobox"
        placeholder="Search bonds, issuers, settlements"
        aria-label="Search bonds, issuers and settlements"
        aria-expanded={showPanel}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={
          showPanel && results[active] ? `${listId}-${active}` : undefined
        }
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        onKeyDown={onKeyDown}
      />

      {showPanel ? (
        <ul
          className="search__results"
          id={listId}
          role="listbox"
          aria-label="Search results"
        >
          {results.length === 0 ? (
            <li className="search__empty">
              Nothing matches “{query.trim()}”. Try a bond name, an issuer, or a
              settlement reference such as VEIL-2187.
            </li>
          ) : (
            results.map((result, index) => (
              <li
                key={result.id}
                id={`${listId}-${index}`}
                role="option"
                aria-selected={index === active}
                className="search__option"
                data-active={index === active}
                onMouseEnter={() => setActive(index)}
                onClick={() => go(result)}
              >
                <p className="search__option-title">{result.title}</p>
                <p className="search__option-sub">
                  {KIND_LABEL[result.kind]} · {result.subtitle}
                </p>
              </li>
            ))
          )}
        </ul>
      ) : null}
    </div>
  );
}
