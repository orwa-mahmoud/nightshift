import type { Plan } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import { holdRequests, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PLAN_ACTIONS } from "./action-keys";
import { ItemToPlan } from "@shared/items/ItemToPlan";
import { ManagePlan } from "./ManagePlan";
import { ManagePlanActions } from "./ManagePlanActions";
import { planPagePath } from "./paths";

const item = (number: number, title: string, state: string) => ({ number, id: `i${String(number)}`, title, state });
const PLAN = { key: "later", name: "Later", items: [item(1, "Lamp", ITEM_STATES.open), item(2, "Door", ITEM_STATES.ticked)] } as unknown as Plan;

describe("a waiting plan's own menu", () => {
  afterEach(() => vi.unstubAllGlobals());

  const show = (screenPart = <ManagePlan projectId="p1" plan={PLAN} />) => {
    const sent: unknown[] = [];
    const catalog = new ActionCatalog();
    stubFetch(({ url, body, method }) => {
      if (method === "GET") return Response.json({ plans: [PLAN, { ...PLAN, key: "bright-house", name: "Bright house" }] });
      sent.push({ url, body });
      const { op } = body as { op: string };
      return Response.json({ planKey: op === "delete" ? null : "bright-garden", drafts: [] });
    });
    const router = createMemoryRouter([{ path: "*", element: <><ManagePlanActions />{screenPart}</> }], { initialEntries: [planPagePath("p1", "later")] });
    renderWithProviders(<RouterProvider router={router} />, { catalog });
    return { sent, router, catalog };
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

  it("leaves a person who went to another page while the plan was deleted where they are", async () => {
    const { router } = show();
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    const answer = holdRequests("POST");
    fireEvent.click(within(await screen.findByTestId("delete-plan")).getByRole("button", { name: "Delete" }));
    await act(() => router.navigate("/elsewhere"));
    await act(async () => {
      answer();
      await new Promise((resolve) => { setTimeout(resolve, 50); });
    });
    expect(router.state.location.pathname).toBe("/elsewhere");
  });

  it("moves an item its writer gave no id by its place in the list", async () => {
    const { sent } = show(<ItemToPlan projectId="p1" actionKey={PLAN_ACTIONS.itemToPlan} on={{ planKey: "later", item: 1, copy: false }} title="Lamp" except="later" onClose={() => undefined} />);
    fireEvent.click(await screen.findByRole("combobox", { name: "Plan" }));
    fireEvent.click(await screen.findByRole("option", { name: "Bright house" }));
    fireEvent.click(screen.getByRole("button", { name: "Move it" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/plans/later/manage", body: { op: "item", item: 1, to: "Bright house", copy: false } }]); });
  });

  it("never starts a plan by a name an agent misspelled, and says which plans wait", async () => {
    const { sent, catalog } = show();
    await screen.findByRole("button", { name: "Rename" });
    const move = (to: string, more = {}) => catalog.execute(clickCall(PLAN_ACTIONS.itemToPlan, { projectId: "p1", planKey: "later", item: "i1", to, ...more }));
    expect(await move("Brihgt house")).toMatchObject({ status: RECEIPT_STATUSES.failed, detail: expect.stringContaining("Later, Bright house") as unknown });
    expect(sent).toEqual([]);
    await move("bright-house");
    await move("Harbour", { newPlan: true });
    expect(sent.map((each) => (each as { body: { to: string } }).body.to)).toEqual(["Bright house", "Harbour"]);
  });
});
