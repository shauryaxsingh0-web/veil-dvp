import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Button } from "@/components/ui/Button";
import { Disclosure } from "@/components/ui/Disclosure";
import { ProtectedValue } from "@/components/ui/ProtectedValue";
import { SourceLabel } from "@/components/ui/SourceLabel";
import { Timeline } from "@/components/ui/Timeline";
import type { Stage, TokenAmount } from "@/lib/domain";

const PRICE: TokenAmount = { base: 95_000_000_000n, decimals: 6, symbol: "mUSD" };

describe("confidential value masking", () => {
  it("shows no digits until the user reveals", () => {
    render(<ProtectedValue onReveal={async () => PRICE} />);
    expect(screen.queryByText(/95,000/)).toBeNull();
    expect(screen.getByText(/is protected and not shown/)).toBeInTheDocument();
  });

  it("reveals only on an explicit action, and can be hidden again", async () => {
    const user = userEvent.setup();
    const onReveal = vi.fn(async () => PRICE);
    render(<ProtectedValue onReveal={onReveal} />);

    // Not fetched on render — the plaintext is not even requested until asked.
    expect(onReveal).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: /reveal privately/i }));
    await waitFor(() => expect(screen.getByText("95,000.00 mUSD")).toBeInTheDocument());
    expect(onReveal).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: /hide/i }));
    expect(screen.queryByText("95,000.00 mUSD")).toBeNull();
  });

  it("reports a failure without leaking anything about the value", async () => {
    const user = userEvent.setup();
    render(
      <ProtectedValue
        onReveal={async () => {
          throw new Error("95,000.00 must never reach the UI");
        }}
      />,
    );
    await user.click(screen.getByRole("button", { name: /reveal privately/i }));
    await waitFor(() =>
      expect(screen.getByRole("alert")).toHaveTextContent(
        "That amount could not be revealed here.",
      ),
    );
    // The thrown message must not be rendered.
    expect(screen.queryByText(/95,000/)).toBeNull();
  });

  it("offers no reveal control to someone who cannot decrypt", () => {
    render(<ProtectedValue onReveal={async () => PRICE} canReveal={false} />);
    expect(screen.queryByRole("button", { name: /reveal/i })).toBeNull();
    expect(screen.getByText(/only the parties can reveal this/i)).toBeInTheDocument();
  });
});

describe("double submission", () => {
  it("blocks a second activation while busy", async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    render(
      <Button busy onClick={onClick}>
        Create settlement
      </Button>,
    );
    const button = screen.getByRole("button");
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute("aria-busy", "true");

    await user.click(button).catch(() => undefined);
    expect(onClick).not.toHaveBeenCalled();
  });
});

describe("source labelling", () => {
  it("says demo data for the demo adapter", () => {
    render(<SourceLabel source="demo" />);
    expect(screen.getByText("Simulated data")).toBeInTheDocument();
  });

  it("says local validator for a real one", () => {
    render(<SourceLabel source="local-validator" />);
    expect(screen.getByText("Local validator")).toBeInTheDocument();
  });
});

describe("advanced details disclosure", () => {
  it("is collapsed by default and opens on activation", async () => {
    const user = userEvent.setup();
    render(
      <Disclosure summary="Advanced details">
        <p>Program identifier</p>
      </Disclosure>,
    );
    const details = screen.getByText("Advanced details").closest("details");
    expect(details).not.toHaveAttribute("open");

    await user.click(screen.getByText("Advanced details"));
    expect(details).toHaveAttribute("open");
  });
});

describe("the settlement timeline", () => {
  const stages: Stage[] = [
    {
      id: "created",
      title: "Settlement created",
      note: "The seller set the terms.",
      state: "done",
      where: "on-chain",
      visibility: "public",
    },
    {
      id: "reserved",
      title: "Funds reserved",
      note: "Payment moved into a secure trade account.",
      state: "active",
      where: "on-chain",
      visibility: "protected",
    },
    {
      id: "closed",
      title: "Trade closed",
      note: "Accounts closed.",
      state: "pending",
      where: "on-chain",
      visibility: "public",
    },
  ];

  it("uses an ordered list so order is conveyed without sight", () => {
    render(<Timeline stages={stages} />);
    expect(screen.getByRole("list")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(3);
  });

  it("announces each step's state in text, not only by colour", () => {
    render(<Timeline stages={stages} />);
    expect(screen.getByText(/— completed/)).toBeInTheDocument();
    expect(screen.getByText(/— in progress/)).toBeInTheDocument();
    expect(screen.getByText(/— not started yet/)).toBeInTheDocument();
  });

  it("marks which steps keep the amount protected", () => {
    render(<Timeline stages={stages} />);
    expect(screen.getAllByText("Amount protected")).toHaveLength(1);
    expect(screen.getAllByText("Visible to everyone")).toHaveLength(2);
  });
});
