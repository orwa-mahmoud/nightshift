import type { Plan } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { ManagePlan } from "./ManagePlan";
import { ManagePlanActions } from "./ManagePlanActions";
import { planPagePath } from "./paths";

const item = (number: number, title: string, state: string) => ({ number, id: `i${String(number)}`, title, state });
const PLAN = { key: "later", name: "Later", items: [item(1, "Lamp", ITEM_STATES.open), item(2, "Door", ITEM_STATES.ticked)] } as unknown as Plan;

describe("a waiting plan's own menu", () => {
  afterEach(() => vi.unstubAllGlobals());

  const show = () => {
    const sent: unknown[] = [];
    stubFetch(({ url, body, method }) => {
      if (method === "GET") return Response.json({ plans: [PLAN, { ...PLAN, key: "bright-house", name: "Bright house" }] });
      sent.push({ url, body });
      const { op } = body as { op: string };
      return Response.json({ planKey: op === "delete" ? null : "bright-garden", drafts: [] });
    });
    const router = createMemoryRouter([{ path: "*", element: <><ManagePlanActions /><ManagePlan projectId="p1" plan={PLAN} /></> }], { initialEntries: [planPagePath("p1", "later")] });
    renderWithProviders(<RouterProvider router={router} />);
    return { sent, router };
  };

  it("renames the plan to a name no other one has, and its page follows it", async () => {
    const { sent, router } = show();
    fireEvent.click(await screen.findByRole("button", { name: "Rename" }));
    const form = within(await screen.findByTestId("rename-plan"));
    fireEvent.change(form.getByRole("textbox", { name: "Name" }), { target: { value: "bright  House" } });
    expect(await form.findByText("A plan with this name is waiting already. Give this one another name.")).toBeInTheDocument();
    expect(form.getByRole("button", { name: "Rename" })).toBeDisabled();
    fireEvent.change(form.getByRole("textbox", { name: "Name" }), { target: { value: "Bright garden" } });
    fireEvent.click(form.getByRole("button", { name: "Rename" }));
    await waitFor(() => { expect(router.state.location.pathname).toBe(planPagePath("p1", "bright-garden")); });
    expect(sent).toEqual([{ url: "/api/projects/p1/plans/later/manage", body: { op: "rename", name: "Bright garden" } }]);
  });

  it("names the open items before it deletes, and keeps them as drafts unless told not to", async () => {
    const { sent, router } = show();
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    const dialog = within(await screen.findByTestId("delete-plan"));
    expect(dialog.getByText("Lamp")).toBeInTheDocument();
    expect(dialog.queryByText("Door")).toBeNull();
    fireEvent.click(dialog.getByRole("button", { name: "Delete" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/plans/later/manage", body: { op: "delete", keepItems: true } }]); });
    await waitFor(() => { expect(router.state.location.search).toBe("?tab=plans"); });
  });
});
