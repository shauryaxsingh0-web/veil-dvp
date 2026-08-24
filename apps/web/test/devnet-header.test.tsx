import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { TopBar } from "@/components/shell/TopBar";

vi.mock("next/navigation", () => ({ usePathname: () => "/devnet" }));

describe("devnet route header", () => {
  it("labels the connected route as public devnet rather than simulated", () => {
    render(
      <TopBar
        network={{
          label: "Simulated UI",
          kind: "demo",
          connected: true,
          note: "Simulated records only.",
          paused: false,
        }}
      />,
    );

    expect(screen.getByText("Solana devnet")).toBeInTheDocument();
    expect(screen.queryByText("Simulated UI")).toBeNull();
  });
});
