import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PlanPicker } from "./PlanPicker";

const waiting = (key: string, name: string) => ({ key, path: null, name, contract: "", gates: [], items: [], record: null });

describe("the plan something joins", () => {
  afterEach(() => vi.unstubAllGlobals());

  const show = (except?: string) => {
    const chosen = vi.fn<(plan: string) => void>();
    stubFetch(() => Response.json({ plans: [waiting("lights", "Lights"), waiting("doors", "Doors")] }));
    const Form = () => {
      const [plan, setPlan] = useState("");
      return <PlanPicker projectId="p1" label="Plan" value={plan} onChange={(next) => { setPlan(next); chosen(next); }} {...(except === undefined ? {} : { except })} />;
    };
    renderWithProviders(<Form />);
    return { chosen, list: () => screen.findByRole("combobox", { name: "Plan" }) };
  };

  it("never takes a misspelled name for a new plan's", async () => {
    const { chosen, list } = show();
    await userEvent.click(await list());
    await userEvent.keyboard("Lihgts");
    await userEvent.tab();
    expect(await list()).toHaveValue("");
    expect(chosen.mock.calls.filter(([plan]) => plan !== "")).toEqual([]);
  });

  it("starts a new plan only when that is chosen, by the name written for it", async () => {
    const { chosen, list } = show();
    await userEvent.click(await list());
    await userEvent.click(await screen.findByRole("option", { name: "New plan" }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Name of the new plan" }), "Lights on");
    expect(chosen.mock.lastCall).toEqual(["Lights on"]);
    // Looking at a plan that waits keeps the name for when the person comes back.
    await userEvent.click(await list());
    await userEvent.click(await screen.findByRole("option", { name: "Doors" }));
    expect(chosen.mock.lastCall).toEqual(["Doors"]);
    await userEvent.click(await list());
    await userEvent.click(await screen.findByRole("option", { name: "New plan" }));
    expect(chosen.mock.lastCall).toEqual(["Lights on"]);
  });

  it("does not offer the plan the thing is already in", async () => {
    const { list } = show("lights");
    await userEvent.click(await list());
    await waitFor(() => { expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["Doors", "New plan"]); });
  });
});
