/**
 * Regression guards for the header on a phone.
 *
 * These read the stylesheet rather than the DOM, which is unusual and needs
 * justifying: **jsdom does not do layout or media queries.** A rendering test
 * cannot see this class of bug at all, so a test that rendered `<TopBar>` and
 * asserted the Create button was absent would pass whether or not the CSS
 * actually hid it. Reading the rule that does the hiding is the only assertion
 * available that would have caught what actually happened.
 *
 * What actually happened, so the next person understands why this file exists:
 *
 *   .topbar__create--desktop { display: none }   inside @media (max-width: 800px)
 *
 * lost to a later `.btn { display: inline-flex }` — equal specificity, and at
 * equal specificity **source order wins**. So the 169px "Create settlement"
 * button stayed in the header on a phone, the bar overflowed by 94px, and the
 * Menu button was pushed entirely off-screen: the navigation was unreachable on
 * mobile. The author had already hit this exact trap once and fixed it for
 * `.nav__toggle`; the second instance was simply missed.
 *
 * Measured in a real browser at 375px before and after: `scrollWidth` 469 -> 375.
 */

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(resolve(import.meta.dirname, "../app/components.css"), "utf8");

/** Extract the body of the first `@media (max-width: <max>)` block. */
function mediaBlock(max: string): string {
  const start = css.indexOf(`@media (max-width: ${max})`);
  if (start === -1) return "";
  let depth = 0;
  for (let i = css.indexOf("{", start); i < css.length; i++) {
    if (css[i] === "{") depth++;
    else if (css[i] === "}" && --depth === 0) return css.slice(start, i + 1);
  }
  return "";
}

describe("the header on a phone", () => {
  it("hides the desktop Create button with a selector that can actually win", () => {
    const block = mediaBlock("800px");
    expect(block).not.toBe("");

    // The `.btn` qualifier is the whole point. Without it the rule is defeated
    // by source order and the button stays on screen.
    expect(block).toContain(".btn.topbar__create--desktop");

    // And the unqualified form must not be what does the hiding. This is the
    // exact regression: a well-meaning tidy-up that drops `.btn` reintroduces
    // a 94px overflow that no rendering test in this suite would notice.
    const unqualified = /(^|[^.\w])\.topbar__create--desktop\s*\{/m.test(block);
    expect(unqualified).toBe(false);
  });

  it("hides the menu toggle on desktop with the same qualification", () => {
    // The original instance of the trap. Pinned so the pair stay consistent.
    expect(css).toContain(".btn.nav__toggle");
  });

  it("keeps the simulated-UI badge unwrapped, and buys room for it instead", () => {
    // The badge is the label that tells a reader these screens are simulated.
    // Truncating it to reclaim three pixels would be the wrong trade, so the
    // narrow-phone rule tightens the header's own padding instead.
    expect(css).toMatch(/\.badge\s*\{[^}]*white-space:\s*nowrap/);
    expect(mediaBlock("26rem")).toContain(".topbar__inner");
  });
});
