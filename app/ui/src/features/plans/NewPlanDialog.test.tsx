import type { PlanTemplate } from "@contracts/plans";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { asksForPicks, NewPlanDialog } from "./NewPlanDialog";

const entry = (key: string, title: string, inUse = false): PlanTemplate => ({ key, title, text: `## ${title}\n`, inUse });
const CONTRACTS = [entry("lenient", "Lenient — a quick pass"), entry("recommended", "Recommended — work to completion", true)];
const ITEMS = [entry("recommended", "Recommended — a title and what the person wants", true)];

describe("NewPlanDialog", () => {
  it("asks only when a catalog offers more than one entry", () => {
    expect(asksForPicks(ITEMS, ITEMS)).toBe(false);
    expect(asksForPicks(CONTRACTS, ITEMS)).toBe(true);
    expect(asksForPicks(ITEMS, CONTRACTS)).toBe(true);
  });

  it("offers the contract in use already chosen, asks nothing of a catalog with one entry, and starts with what is picked", async () => {
    const onStart = vi.fn();
    renderWithProviders(<NewPlanDialog opened onClose={vi.fn()} contracts={CONTRACTS} items={ITEMS} onStart={onStart} busy={false} />);
    const dialog = await screen.findByTestId("new-plan-dialog");
    expect(within(dialog).getByRole("combobox", { name: "Plan contract" })).toHaveValue("Recommended — work to completion");
    expect(within(dialog).queryByRole("combobox", { name: "Plan item template" })).toBeNull();

    await userEvent.click(within(dialog).getByRole("button", { name: "New plan" }));
    expect(onStart).toHaveBeenLastCalledWith({ contract: "recommended", itemTemplate: "recommended", profile: null });

    await userEvent.click(within(dialog).getByRole("combobox", { name: "Plan contract" }));
    await userEvent.click(await screen.findByRole("option", { name: "Lenient — a quick pass" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "New plan" }));
    expect(onStart).toHaveBeenLastCalledWith({ contract: "lenient", itemTemplate: "recommended", profile: null });
  });
});
