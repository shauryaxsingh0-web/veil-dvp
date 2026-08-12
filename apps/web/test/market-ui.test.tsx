import { describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MarketView } from "@/app/market/MarketView";
import { SettlementsView } from "@/app/settlements/SettlementsView";
import { DemoAdapter } from "@/lib/adapter/demo";
import type { BuyRequest, SellListing, Settlement } from "@/lib/domain";

const adapter = new DemoAdapter();

async function marketFixtures(): Promise<{
  listings: readonly SellListing[];
  requests: readonly BuyRequest[];
  now: number;
}> {
  const [listings, requests, now] = await Promise.all([
    adapter.listSellListings(),
    adapter.listBuyRequests(),
    adapter.now(),
  ]);
  return { listings, requests, now };
}

function rows() {
  const table = document.querySelector("table");
  return table ? within(table as HTMLElement).queryAllByRole("row").length - 1 : 0;
}

describe("the market view", () => {
  it("renders sell listings with what is discoverable and no price", async () => {
    const { listings, requests, now } = await marketFixtures();
    render(
      <MarketView listings={listings} requests={requests} now={now} initialQuery="" />,
    );

    expect(screen.getByRole("tab", { name: /Bonds for sale/ })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(screen.getAllByText("Mock Treasury Note 2035").length).toBeGreaterThan(0);
    // Column headers describe the instrument, never a price.
    expect(screen.getByRole("columnheader", { name: "Coupon" })).toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: /price/i })).toBeNull();
    expect(document.body.textContent).not.toMatch(/95[,.]000/);
  });

  it("switches to requests to buy", async () => {
    const user = userEvent.setup();
    const { listings, requests, now } = await marketFixtures();
    render(
      <MarketView listings={listings} requests={requests} now={now} initialQuery="" />,
    );

    await user.click(screen.getByRole("tab", { name: /Requests to buy/ }));
    expect(screen.getByRole("columnheader", { name: "Wanted" })).toBeInTheDocument();
    expect(
      screen.getByRole("columnheader", { name: "Maturity range" }),
    ).toBeInTheDocument();
  });

  it("filters, shows a Reset control, and restores every row", async () => {
    const user = userEvent.setup();
    const { listings, requests, now } = await marketFixtures();
    render(
      <MarketView listings={listings} requests={requests} now={now} initialQuery="" />,
    );

    const before = rows();
    expect(before).toBe(listings.length);
    // No reset offered until something is actually filtered.
    expect(screen.queryByRole("button", { name: "Reset filters" })).toBeNull();

    await user.selectOptions(screen.getByLabelText("Currency"), "EUR");
    await waitFor(() => expect(rows()).toBeLessThan(before));

    await user.click(screen.getByRole("button", { name: "Reset filters" }));
    await waitFor(() => expect(rows()).toBe(before));
  });

  it("explains an empty result and offers a way out", async () => {
    const user = userEvent.setup();
    const { listings, requests, now } = await marketFixtures();
    render(
      <MarketView listings={listings} requests={requests} now={now} initialQuery="" />,
    );

    await user.type(screen.getByLabelText("Search"), "nothing-matches-this");
    expect(await screen.findByText("Nothing matches")).toBeInTheDocument();
    expect(screen.getByText(/Widen the maturity range/)).toBeInTheDocument();
    expect(
      screen.getAllByRole("button", { name: "Reset filters" }).length,
    ).toBeGreaterThan(0);
  });

  it("labels the source of every result", async () => {
    const { listings, requests, now } = await marketFixtures();
    render(
      <MarketView listings={listings} requests={requests} now={now} initialQuery="" />,
    );
    expect(screen.getByText("Simulated data")).toBeInTheDocument();
  });
});

describe("the settlements view", () => {
  async function settlements(): Promise<{ list: readonly Settlement[]; now: number }> {
    const [list, now] = await Promise.all([adapter.listSettlements(), adapter.now()]);
    return { list, now };
  }

  it("groups by what the user has to do, with live counts", async () => {
    const { list, now } = await settlements();
    render(<SettlementsView settlements={list} now={now} />);

    const needsAction = screen.getByRole("tab", { name: /Needs action/ });
    expect(needsAction).toHaveAttribute("aria-selected", "true");
    expect(rows()).toBe(list.filter((s) => s.bucket === "needs-action").length);
  });

  it("shows completed history under its own tab", async () => {
    const user = userEvent.setup();
    const { list, now } = await settlements();
    render(<SettlementsView settlements={list} now={now} />);

    await user.click(screen.getByRole("tab", { name: /Completed/ }));
    await waitFor(() =>
      expect(rows()).toBe(list.filter((s) => s.bucket === "completed").length),
    );
    expect(screen.getAllByText("Exchange complete").length).toBeGreaterThan(0);
  });

  it("honours the tab requested by the URL", async () => {
    const { list, now } = await settlements();
    render(<SettlementsView settlements={list} now={now} initialTab="all" />);
    expect(screen.getByRole("tab", { name: /All/ })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(rows()).toBe(list.length);
  });

  it("searches history and resets", async () => {
    const user = userEvent.setup();
    const { list, now } = await settlements();
    render(<SettlementsView settlements={list} now={now} initialTab="all" />);

    await user.type(screen.getByLabelText("Search"), "VEIL-2187");
    await waitFor(() => expect(rows()).toBe(1));

    await user.click(screen.getByRole("button", { name: "Reset filters" }));
    await waitFor(() => expect(rows()).toBe(list.length));
  });

  it("never renders an internal state name", async () => {
    const { list, now } = await settlements();
    render(<SettlementsView settlements={list} now={now} initialTab="all" />);
    const text = document.body.textContent ?? "";
    for (const internal of [
      "waiting-for-other-party",
      "ready-to-exchange",
      "funds-returned",
    ]) {
      expect(text).not.toContain(internal);
    }
  });

  it("shows a useful empty state when a filter matches nothing", async () => {
    const user = userEvent.setup();
    const { list, now } = await settlements();
    render(<SettlementsView settlements={list} now={now} initialTab="all" />);

    await user.type(screen.getByLabelText("Search"), "zzzz-no-such-thing");
    expect(await screen.findByText("Nothing here")).toBeInTheDocument();
    expect(
      screen.getAllByRole("button", { name: "Reset filters" }).length,
    ).toBeGreaterThan(0);
  });
});
