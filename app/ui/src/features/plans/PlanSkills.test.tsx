import type { Assignment, Plan } from "@contracts/plans";
import { ActionCatalog } from "@shared/catalog/catalog";
import { createMemoryRouter, RouterProvider } from "react-router";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../test/agents";
import { characterOf, charactersOf } from "../../../test/characters";
import { NO_CATALOGS, NO_LABELS, stubFetch } from "../../../test/fetch-stub";
import { NO_ROLES, NO_WORK, NOTHING_LACKS } from "../../../test/plans";
import { openEvery } from "../../../test/item-lines";
import { renderWithProviders } from "../../../test/render";
import { ruleSetting, settingsAnswer } from "../../../test/rule-settings";
import { PlanActions } from "./PlanActions";
import { PlanPage } from "./PlanPage";

const PDF = { source: "personal", key: "pdf" };
const CHARTS = { source: "personal", key: "charts" };
const TIDY = { source: "personal", key: "tidy" };

let plan: Plan;
let written: unknown[];

const open = async (coordinator: Assignment | null) => {
  plan = { key: "tides", name: "Tides", path: null, updated: null, contract: "", gates: [], roles: NO_ROLES, record: null, ...NOTHING_LACKS, items: [] };
  plan = { ...plan, team: { ...plan.team, coordinator } };
  const router = createMemoryRouter([{ path: "/projects/:projectId/plans/:planKey", element: <><PlanActions /><PlanPage /></> }], { initialEntries: ["/projects/p1/plans/tides"] });
  renderWithProviders(<RouterProvider router={router} />, { catalog: new ActionCatalog() });
  await openEvery("Skills");
};

describe("the skills of a plan", () => {
  beforeEach(() => {
    written = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        const change = body as { to: Assignment | null };
        written.push(change);
        plan = { ...plan, team: { ...plan.team, coordinator: change.to } };
        return Response.json({ plan, itemId: null });
      }
      if (url === "/api/characters") return Response.json(charactersOf([characterOf("k3x9", "Ada", { skills: [{ ...CHARTS, enabled: true }] })]));
      if (url === "/api/skills") return Response.json({ sources: [{ id: "personal", kind: "personal", name: "", state: "ready" }], skills: [{ ...PDF, description: "Read forms." }, { ...CHARTS, description: "Draw charts." }, { ...TIDY, description: "Tidy up." }], problems: [] });
      if (url.endsWith("/contract-templates")) return Response.json({ contracts: [], items: [], profiles: [{ key: "house", title: "House", inUse: false, contract: null, itemTemplate: null, skills: [PDF], brainstorming: null, evidence: null, review: null, forPlan: true }] });
      if (url.includes("/settings?")) return Response.json(settingsAnswer([ruleSetting("plan.profile", { value: "house", source: "own" })]));
      if (url.endsWith("/plans/tides/agents")) return Response.json({ agents: [], misread: [] });
      if (url.endsWith("/work")) return Response.json({ work: NO_WORK });
      if (url.startsWith("/api/councils")) return Response.json({ councils: [] });
      if (url === "/api/projects") return Response.json({ listPath: "", projects: [] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude", ["opus"]));
      if (url.endsWith("/agent-defaults")) return Response.json({ agents: { coordinator: { host: "" }, builder: { host: "" }, reviewer: { host: "" } } });
      if (url.endsWith("/catalogs")) return Response.json(NO_CATALOGS);
      if (url.endsWith("/labels")) return Response.json(NO_LABELS);
      return Response.json({ plan });
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("says which came from the profile, which from the character and which were added here", async () => {
    await open({ character: { id: "k3x9", name: "Ada" }, skills: [{ ...PDF, on: true }, { ...TIDY, on: true }] });
    expect(within(await screen.findByRole("list", { name: "From the profile House" })).getByText("pdf")).toBeVisible();
    expect(within(await screen.findByRole("list", { name: "From the character Ada" })).getByText("charts")).toBeVisible();
    expect(within(screen.getByRole("list", { name: "Added on this plan" })).getByText("tidy")).toBeVisible();
  });

  it("takes one of the profile's off the plan, keeps it in sight and puts it back", async () => {
    await open({ skills: [{ ...PDF, on: true }] });
    const own = await screen.findByRole("list", { name: "From the profile House" });
    await userEvent.click(within(own).getByRole("button", { name: /pdf/ }));
    await waitFor(() => { expect(written).toEqual([expect.objectContaining({ op: "agent", at: "coordinator", to: null })]); });
    await waitFor(() => { expect(screen.getByRole("button", { name: "Use pdf on this plan again" })).toBeEnabled(); });
    await userEvent.click(screen.getByRole("button", { name: "Use pdf on this plan again" }));
    await waitFor(() => { expect(written[1]).toEqual(expect.objectContaining({ at: "coordinator", to: { skills: [{ ...PDF, on: true }] } })); });
  });

  it("adds one beside the agent the Coordinator works on", async () => {
    await open({ host: "claude", model: "opus" });
    const part = await screen.findByTestId("plan-skills");
    await userEvent.click(await within(part).findByRole("combobox", { name: "Add a skill" }));
    await userEvent.click(await screen.findByRole("option", { name: /^tidy/ }));
    await waitFor(() => { expect(written).toEqual([expect.objectContaining({ at: "coordinator", to: { host: "claude", model: "opus", skills: [{ ...TIDY, on: true }] } })]); });
    expect(within(await screen.findByRole("list", { name: "Added on this plan" })).getByText("tidy")).toBeVisible();
  });
});
