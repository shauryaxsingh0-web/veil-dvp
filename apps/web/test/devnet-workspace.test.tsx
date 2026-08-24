import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import DevnetPage from "@/app/devnet/page";

describe("live devnet workspace", () => {
  it("keeps the public-network boundary explicit and asks for a wallet", async () => {
    const user = userEvent.setup();
    render(<DevnetPage />);

    expect(
      screen.getByRole("heading", {
        name: "Atomic settlement, operated from your wallet",
      }),
    ).toBeInTheDocument();
    expect(screen.getByText(/Devnet only/i)).toBeInTheDocument();
    expect(
      screen.getByText(/DDcbHcd32dQVXhtVDLQ4HgGeNWwcuJpUF7ZaXgoWyGmL/),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Create on devnet" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "Connect Solana wallet" }));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "No compatible Solana wallet was found",
    );
  });
});
