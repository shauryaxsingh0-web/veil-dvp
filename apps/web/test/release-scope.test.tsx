import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { GuidedDemo } from "@/app/demo/GuidedDemo";
import HomePage from "@/app/page";
import { TopBar } from "@/components/shell/TopBar";

vi.mock("next/navigation", () => ({ usePathname: () => "/" }));

const DEMO_NETWORK = {
  kind: "demo" as const,
  label: "Simulated UI",
  connected: false,
  note: "Simulated records only.",
  paused: false,
};

describe("Hacker House release scope", () => {
  it("presents an explicit demo workspace with no discovery links", async () => {
    const { container } = render(await HomePage());
    const hrefs = [...container.querySelectorAll("a")].map((link) =>
      link.getAttribute("href"),
    );

    expect(screen.getByRole("heading", { name: "Demo workspace" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open live devnet" })).toHaveAttribute(
      "href",
      "/devnet",
    );
    expect(screen.getByRole("link", { name: "Create settlement" })).toHaveAttribute(
      "href",
      "/settlements/new",
    );
    expect(screen.getByRole("link", { name: "Run guided demo" })).toHaveAttribute(
      "href",
      "/demo",
    );
    expect(hrefs.some((href) => href?.startsWith("/market"))).toBe(false);
    expect(hrefs).not.toContain("/assets");
    expect(screen.queryByText("Good morning")).toBeNull();
  });

  it("shows only the settlement product destinations", () => {
    render(<TopBar network={DEMO_NETWORK} />);

    expect(screen.getAllByRole("link", { name: "Overview" })).not.toHaveLength(0);
    expect(screen.getAllByRole("link", { name: "Live devnet" })).not.toHaveLength(0);
    expect(screen.getAllByRole("link", { name: "Settlements" })).not.toHaveLength(0);
    expect(screen.getAllByRole("link", { name: "How it works" })).not.toHaveLength(0);
    expect(screen.getAllByRole("link", { name: "Run guided demo" })).not.toHaveLength(0);
    expect(screen.getAllByRole("link", { name: "Create settlement" })).not.toHaveLength(
      0,
    );
    expect(screen.queryByRole("link", { name: "Market" })).toBeNull();
    expect(screen.queryByRole("link", { name: "My assets" })).toBeNull();
    expect(screen.queryByRole("searchbox")).toBeNull();
  });

  it("starts the guided demo at settlement creation and contains exactly nine steps", () => {
    render(<GuidedDemo settlementId="s-2187" />);

    expect(screen.getByText("Step 1 of 9")).toBeInTheDocument();
    expect(
      screen.getAllByRole("heading", { name: "The seller creates a settlement" }),
    ).toHaveLength(1);
    expect(
      screen.getByRole("list", { name: "Nine-step settlement walkthrough" }),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(9);
    expect(screen.queryByText(/lists a bond/i)).toBeNull();
    expect(screen.queryByText(/buyer finds it/i)).toBeNull();
    expect(screen.queryByText(/requests private terms/i)).toBeNull();
  });
});
