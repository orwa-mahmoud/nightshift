import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { Plan, AgentDefaults } from "@contracts/plans";
import type { ModelPreferences } from "@contracts/settings";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NO_LABELS, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PlanActions } from "./PlanActions";
import { PlanPage } from "./PlanPage";
import { agentOf, overviewOf } from "../../../test/agents";
import { NOTHING_LACKS, NO_PARTS, NO_ROLES, NO_WORK } from "../../../test/plans";

const PLAN: Plan = {
  key: "alpha",
  name: "Alpha",
  path: ".nightshift/staging/plans/alpha.md",
  contract: "# Punch List — Alpha\n\nKeep the contract.\n",
  gates: [], roles: NO_ROLES,
  items: [{ id: "aa11", number: 1, title: "Keep this.", body: "Keep it short.", state: "open", builder: { host: "claude", model: "opus" }, review: "none", fallback: [{ host: "codex" }], competition: null, ...NO_PARTS, priority: null }],
  record: null, ...NOTHING_LACKS,
};
const SEAT = { host: "", model: "", effort: "" };
const WORKERS: AgentDefaults = { coordinator: { host: "claude", model: "opus", effort: "" }, builder: SEAT, reviewer: SEAT };
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

let posts: { url: string; body: unknown }[];
let refuseAssignment: boolean;
let shown: Plan;
let workerDefaultsAvailable: boolean;

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter(
    [
      { path: "/projects/:projectId/plans/:planKey", element: <><PlanActions /><PlanPage /></> },
      { path: "/projects/:projectId", element: <p>Runs of the project</p> },
    ],
    { initialEntries: ["/projects/p1/plans/alpha"] },
  );
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return { catalog, router };
};

let claudeModels: string[];
let modelChoices: ModelPreferences;

describe("the plan screen", () => {
  beforeEach(() => {
    posts = [];
    shown = PLAN;
    refuseAssignment = false;
    workerDefaultsAvailable = true;
    claudeModels = ["opus"];
    modelChoices = { connections: {}, roles: {}, projects: {} };
    stubFetch(({ url, method, body }) => {
      if (url.endsWith("/labels")) return json(NO_LABELS);
      if (method === "POST") {
        posts.push({ url, body });
        if (url.endsWith("/assignment") && refuseAssignment) return json({ error: "invalid-request", detail: "no item aa11" }, 400);
        if (url.endsWith("/agent-defaults")) return json({ agents: WORKERS });
        if (url.endsWith("/shifts")) return json({ outcome: "started", shiftId: "alpha-run" });
        return json({ plan: shown });
      }
      if (url.startsWith("/api/councils")) return json({ councils: [] });
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", claudeModels));
      if (url === "/api/settings") return json({ settings: { models: modelChoices }, hasOwnBackground: false });
      if (url === "/api/agents/codex") return json(agentOf("codex", ["gpt-5"]));
      if (url.endsWith("/start-options")) return json({ branch: "main", branches: ["main", "shift/alpha"], settings: ["mina"], coordinator: WORKERS.coordinator, planRoomOpen: false });
      if (url.endsWith("/work")) return json({ work: NO_WORK });
      if (url.endsWith("/agent-defaults")) {
        return workerDefaultsAvailable ? json({ agents: WORKERS }) : json({ error: ERROR_CODES.internal }, HTTP_STATUS.internalError);
      }
      return json({ plan: shown });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("says which roles an item takes from the plan's own lines, and which from the project", async () => {
    const [item] = PLAN.items;
    if (item === undefined) throw new Error("the plan has no item");
    shown = {
      ...PLAN,
      roles: { builder: { host: "codex", model: "gpt-6.2-sol" }, review: null, fallback: [{ host: "cursor", model: "composer-2.5" }, { host: "antigravity" }] },
      items: [{ ...item, builder: null, review: null, fallback: [] }],
    };
    start();
    const row = await screen.findByTestId("plan-item");
    const line = within(row).getByTestId("plan-item-roles");
    expect(line).toHaveTextContent("Builds it: codex · gpt-6.2-sol");
    expect(line).toHaveTextContent("Reviews it: Project default");
    expect(line).toHaveTextContent("Takes over: cursor · composer-2.5 then antigravity");
    await userEvent.click(within(row).getByRole("button", { name: "Change" }));
    expect(within(row).getByRole("combobox", { name: "Builds it" })).toHaveAttribute("placeholder", "From the plan: codex · gpt-6.2-sol");
    expect(within(row).getByRole("combobox", { name: "Reviews it" })).toHaveAttribute("placeholder", "Project default");
    expect(within(row).getByPlaceholderText(/^From the plan: cursor/)).toHaveAttribute("placeholder", "From the plan: cursor · composer-2.5 then antigravity");
  });

  it("shows an item's text and the contract, and saves an item's changed seats with the others as they were", async () => {
    shown = { ...PLAN, items: PLAN.items.map((item) => ({ ...item, builder: { host: "claude", model: "opus", effort: "high" } })) };
    start();
    expect(await screen.findByText(/Keep the contract\./)).toBeInTheDocument();
    const item = await screen.findByTestId("plan-item");
    expect(within(item).getByTestId("plan-item-body")).toHaveTextContent("Keep it short.");
    await userEvent.click(within(item).getByRole("button", { name: "Change" }));
    const save = within(item).getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();
    await userEvent.click(within(item).getByRole("combobox", { name: "Reviews it" }));
    await userEvent.click(await screen.findByRole("option", { name: "claude · opus" }));
    await userEvent.click(save);
    await waitFor(() => {
      expect(posts).toEqual([{ url: "/api/projects/p1/plans/alpha/items/aa11/assignment", body: { builder: { host: "claude", model: "opus", effort: "high" }, review: { host: "claude", model: "opus" }, fallback: [{ host: "codex" }] } }]);
    });
    expect(await within(item).findByRole("status")).toHaveTextContent("Saved");
  });

  it("lists the models for the reviewer in the reviewer's own order, and for this project in the project's", async () => {
    claudeModels = ["opus", "sonnet", "haiku"];
    modelChoices = {
      connections: { "claude/sign-in": { order: ["haiku"], hidden: [], disabled: ["sonnet"] } },
      roles: { reviewer: { "claude/sign-in": ["opus", "haiku"] } },
      projects: {},
    };
    start();
    const item = await screen.findByTestId("plan-item");
    await userEvent.click(within(item).getByRole("button", { name: "Change" }));
    const listed = async (label: string): Promise<string[]> => {
      await userEvent.click(within(item).getByRole("combobox", { name: label }));
      const all = (await screen.findAllByRole("option")).map((option) => option.textContent);
      await userEvent.keyboard("{Escape}");
      return all.filter((text) => text.startsWith("claude ·"));
    };
    // The builder follows the order of every picker; sonnet is turned off, so it is offered to neither.
    await waitFor(async () => { expect(await listed("Builds it")).toEqual(["claude · haiku", "claude · opus"]); });
    expect(await listed("Reviews it")).toEqual(["claude · opus", "claude · haiku"]);
  });

  it("says why an item's seats were not saved", async () => {
    refuseAssignment = true;
    start();
    const item = await screen.findByTestId("plan-item");
    await userEvent.click(within(item).getByRole("button", { name: "Change" }));
    await userEvent.click(within(item).getByRole("combobox", { name: "Reviews it" }));
    await userEvent.click(await screen.findByRole("option", { name: "claude · opus" }));
    await userEvent.click(within(item).getByRole("button", { name: "Save" }));
    expect(await within(item).findByText("That request is missing something or has a value the app does not accept.")).toBeInTheDocument();
  });

  it("saves a project default that is set, and offers no save for one that is not", async () => {
    start();
    const defaults = (await screen.findByRole("heading", { name: "Project defaults" })).closest("section");
    if (defaults === null) throw new Error("no project defaults section");
    await userEvent.click(await within(defaults).findByRole("button", { name: "Change" }));
    const saves = await within(defaults).findAllByRole("button", { name: "Save" });
    const [coordinator, helper] = saves;
    expect(helper).toBeDisabled();
    if (coordinator === undefined) throw new Error("no save for the coordinator");
    await userEvent.click(coordinator);
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/agent-defaults", body: { role: "coordinator", host: "claude", model: "opus", effort: "" } }]); });
  });

  it("keeps the plan visible and retries when the project defaults cannot be loaded", async () => {
    workerDefaultsAvailable = false;
    start();
    expect(await screen.findByText(/Keep the contract\./)).toBeInTheDocument();
    const alert = await screen.findByRole("alert");

    workerDefaultsAvailable = true;
    await userEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    await waitFor(() => { expect(screen.getByTestId("project-defaults")).toHaveTextContent("Coordinator: claude · opus"); });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("returns to the project's Plans tab from the plan breadcrumb", async () => {
    const { router } = start();
    await userEvent.click(await screen.findByRole("link", { name: "harbor" }));
    expect(router.state.location).toMatchObject({ pathname: "/projects/p1", search: "?tab=plans" });
  });

  it("clears or sets every seat from one call, and starts the plan on the chosen agent", async () => {
    const { catalog, router } = start();
    await screen.findByTestId("plan-item");
    await catalog.execute(clickCall("plan.assign", { projectId: "p1", planKey: "alpha", item: "aa11", builder: "", review: "codex model gpt-5", fallback: "claude; codex model gpt-5 ;" }));
    await waitFor(() => {
      expect(posts[0]).toEqual({
        url: "/api/projects/p1/plans/alpha/items/aa11/assignment",
        body: { builder: null, review: { host: "codex", model: "gpt-5" }, fallback: [{ host: "claude" }, { host: "codex", model: "gpt-5" }] },
      });
    });
    expect(screen.getByText("Alpha")).toBeInTheDocument();
    await catalog.execute(clickCall("plan.start", { seat: "codex model gpt-5" }));
    await waitFor(() => { expect(posts[1]).toEqual({ url: "/api/projects/p1/shifts", body: { plan: "alpha", host: "codex", background: true, model: "gpt-5" } }); });
    await catalog.execute(clickCall("agents.set", { role: "reviewer", seat: "codex" }));
    await waitFor(() => { expect(posts[2]).toEqual({ url: "/api/projects/p1/agent-defaults", body: { role: "reviewer", host: "codex", model: "", effort: "" } }); });
    expect(router.state.location.pathname).toBe("/projects/p1/plans/alpha");
  });
});
