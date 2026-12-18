import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { Folded } from "./parts";

describe("a long list on the health page", () => {
  it("shows its first five rows and the rest after one click", async () => {
    const rows = Array.from({ length: 8 }, (_, index) => `row ${String(index + 1)}`);
    renderWithProviders(<Folded items={rows}>{(row) => <p key={row}>{row}</p>}</Folded>);
    expect(screen.getAllByText(/^row \d$/)).toHaveLength(5);
    await userEvent.click(screen.getByRole("button", { name: "Show all 8" }));
    expect(screen.getAllByText(/^row \d$/)).toHaveLength(8);
  });
});
