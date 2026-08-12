import { describe, expect, it } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CreateSettlementFlow } from "@/app/settlements/new/CreateSettlementFlow";
import type { Asset } from "@/lib/domain";

/**
 * The critical user journey: trade details -> participant checks -> review ->
 * created. These run against the real demo adapter through the real component,
 * so a change that breaks the flow breaks the test.
 */

const BOND: Asset = {
  mint: "BondMockGiLt2035xxxxxxxxxxxxxxxxxxxxxxxxxxx",
  symbol: "GILT-35",
  name: "Mock Treasury Note 2035",
  decimals: 0,
  participantChecks: true,
  supportsProtectedAmounts: false,
};
const CASH: Asset = {
  mint: "CashMockUSDxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
  symbol: "mUSD",
  name: "Mock Settlement Dollar",
  decimals: 6,
  participantChecks: false,
  supportsProtectedAmounts: true,
};

const APPROVED = "BuYerInvestorMockAddressxxxxxxxxxxxxxxxxxxxx";
const UNAPPROVED = "BuYerNotApprovedMockAddressxxxxxxxxxxxxxxxx0";

async function fillDetails(
  user: ReturnType<typeof userEvent.setup>,
  otherParty: string,
  overrides: { quantity?: string; price?: string; reserved?: string } = {},
) {
  await user.type(screen.getByLabelText("Quantity"), overrides.quantity ?? "100");
  await user.type(screen.getByLabelText("Other party"), otherParty);
  await user.type(
    screen.getByLabelText("Private agreed payment"),
    overrides.price ?? "95000.00",
  );
  await user.type(
    screen.getByLabelText("Public cash reserve"),
    overrides.reserved ?? "120000.00",
  );
}

function renderFlow() {
  return render(<CreateSettlementFlow assets={[BOND, CASH]} />);
}

describe("required-field validation", () => {
  it("refuses to advance with an empty form and names each problem", async () => {
    const user = userEvent.setup();
    renderFlow();

    await user.click(screen.getByRole("button", { name: "Continue" }));

    const errors = await screen.findAllByRole("alert");
    expect(errors.length).toBeGreaterThanOrEqual(3);
    // Three times, correctly: quantity, private payment and public reserve
    // are each empty and each says so on its own field.
    expect(screen.getAllByText("Enter an amount.")).toHaveLength(3);
    expect(
      screen.getByText("Enter the other party's full wallet address."),
    ).toBeInTheDocument();
    // Still on step one.
    expect(
      screen.getByRole("heading", { name: "What are you selling?" }),
    ).toBeInTheDocument();
  });

  it("refuses a reservation smaller than the payment", async () => {
    const user = userEvent.setup();
    renderFlow();
    await fillDetails(user, APPROVED, { price: "95000.00", reserved: "50000.00" });
    await user.click(screen.getByRole("button", { name: "Continue" }));

    expect(
      await screen.findByText(
        "The public cash reserve must be at least the private agreed payment.",
      ),
    ).toBeInTheDocument();
  });

  it("keeps the private payment and public reserve independent", async () => {
    const user = userEvent.setup();
    renderFlow();

    expect(screen.getByText("These are not two prices.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Private agreed payment"), "95000.00");
    expect(screen.getByLabelText("Public cash reserve")).toHaveValue("");
  });

  it("refuses a fractional quantity for a whole-unit asset", async () => {
    const user = userEvent.setup();
    renderFlow();
    await fillDetails(user, APPROVED, { quantity: "1.5" });
    await user.click(screen.getByRole("button", { name: "Continue" }));

    expect(
      await screen.findByText("This asset is whole units only."),
    ).toBeInTheDocument();
  });
});

describe("participant checks", () => {
  it("blocks the journey when the other party is not approved", async () => {
    const user = userEvent.setup();
    renderFlow();
    await fillDetails(user, UNAPPROVED);
    await user.click(screen.getByRole("button", { name: "Continue" }));

    expect(
      await screen.findByRole("heading", { name: "Participant checks" }),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("Not approved")).toBeInTheDocument());
    expect(screen.getByText(/This party cannot receive the asset/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
  });

  it("lets an approved party through", async () => {
    const user = userEvent.setup();
    renderFlow();
    await fillDetails(user, APPROVED);
    await user.click(screen.getByRole("button", { name: "Continue" }));

    await waitFor(() => expect(screen.getByText("Approved")).toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Continue" })).toBeEnabled();
  });
});

describe("review and creation", () => {
  it("masks the payment amount on the review screen", async () => {
    const user = userEvent.setup();
    renderFlow();
    await fillDetails(user, APPROVED);
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(screen.getByText("Approved")).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Continue" }));

    expect(await screen.findByRole("heading", { name: "Review" })).toBeInTheDocument();
    // The price the user typed is not on screen until they ask for it.
    expect(screen.queryByText(/95000\.00 mUSD/)).toBeNull();

    await user.click(screen.getByRole("button", { name: "Show" }));
    expect(screen.getByText("95000.00 mUSD")).toBeInTheDocument();
  });

  it("completes the journey and offers the new settlement", async () => {
    const user = userEvent.setup();
    renderFlow();
    await fillDetails(user, APPROVED);
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(screen.getByText("Approved")).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await screen.findByRole("heading", { name: "Review" });

    await user.click(screen.getByRole("button", { name: "Create settlement" }));

    expect(await screen.findByText("Demo settlement created")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "View settlement" })).toHaveAttribute(
      "href",
      expect.stringContaining("/settlements/"),
    );
  });

  it("keeps progress visible to assistive technology at every step", async () => {
    const user = userEvent.setup();
    renderFlow();
    expect(screen.getByText(/Step 1 of 4: Trade details/)).toBeInTheDocument();

    await fillDetails(user, APPROVED);
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(
      await screen.findByText(/Step 2 of 4: Participant checks/),
    ).toBeInTheDocument();
  });
});
