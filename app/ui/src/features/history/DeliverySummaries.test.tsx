import type { DeliverySummary } from "@contracts/history";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { DeliverySummaries } from "./DeliverySummaries";

const LAMP: DeliverySummary = {
  folder: "lamp",
  path: ".nightshift/archive/history/shifts/lamp.md",
  title: "Fix the lamp",
  usage: "1h working",
  records: null,
  completed: 3,
  covered: 1,
  missing: ["2. Dim it", "3. Count the bulbs"],
  items: [
    { number: 1, id: "aa11", title: "Wire it", outcome: "The lamp turns on.", verification: "Switched it ten times.", limitations: null, decisions: "Keep the old switch: [why](../../lamp/inbox/decisions/switch.md)", references: "abc1234" },
    { number: 2, id: "bb22", title: "Dim it", outcome: "It dims.", verification: null, limitations: null, decisions: null, references: null },
  ],
};

describe("what a condensed shift delivered", () => {
  it("opens each item to its outcome, its check and its decisions once the records are gone, and names what is missing", async () => {
    renderWithProviders(<MemoryRouter><DeliverySummaries projectId="p1" summaries={[LAMP]} /></MemoryRouter>);
    const summary = within(await screen.findByTestId("delivery-summary"));
    expect(summary.getByTestId("coverage")).toHaveTextContent("1 of 3 completed items covered");
    expect(summary.getByTestId("not-covered")).toHaveTextContent("3. Count the bulbs");
    expect(summary.queryByRole("link", { name: "Open its records" })).toBeNull();

    await userEvent.click(summary.getByRole("button", { name: "1. Wire it" }));
    await waitFor(() => { expect(summary.getByText("The lamp turns on.")).toBeVisible(); });
    expect(summary.getByRole("link", { name: "why" })).toHaveAttribute("href", "/api/projects/p1/record-files/.nightshift/archive/lamp/inbox/decisions/switch.md");

    await userEvent.click(summary.getByRole("button", { name: "2. Dim it" }));
    await waitFor(() => { expect(summary.getByText("The summary does not say.")).toBeVisible(); });
  });

  it("leads to the shift's own records while they are there", async () => {
    renderWithProviders(<MemoryRouter><DeliverySummaries projectId="p1" summaries={[{ ...LAMP, records: "lamp~lamp" }]} /></MemoryRouter>);
    expect(await screen.findByRole("link", { name: "Open its records" })).toHaveAttribute("href", "/projects/p1/shifts/lamp~lamp");
  });
});
