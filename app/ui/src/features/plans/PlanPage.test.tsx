import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { AgentDefaults, AgentSeat, Plan, SeatRole } from "@contracts/plans";
import type { ModelPreferences } from "@contracts/settings";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NO_CATALOGS, NO_LABELS, NO_PERMISSIONS, stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { PlanActions } from "./PlanActions";
import { PlanPage } from "./PlanPage";
import { agentOf, overviewOf } from "../../../test/agents";
import { openAgent } from "../../../test/item-lines";
import { NOTHING_LACKS, NO_PARTS, NO_ROLES, NO_TEMPLATES, NO_WORK } from "../../../test/plans";
import { settingsAnswer } from "../../../test/rule-settings";

const PLAN: Plan = {
  key: "alpha",
  name: "Alpha",
  path: ".nightshift/staging/plans/alpha.md",
  updated: null, contract: "# Punch List — Alpha\n\nKeep the contract.\n",
  gates: [], roles: NO_ROLES,
  items: [{ id: "aa11", number: 1, title: "Keep this.", body: "Keep it short.", state: "open", builder: { host: "claude", model: "opus" }, review: "none", reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [{ host: "codex" }], competition: null, ...NO_PARTS, what: "Keep it short.", priority: null }],
  record: null, ...NOTHING_LACKS, opening: { heading: "", text: "Keep the contract.", revision: "o1" },
};
const SEAT = { host: "", connection: "", model: "", effort: "" };
const WORKERS: AgentDefaults = { coordinator: { host: "claude", connection: "", model: "opus", effort: "" }, builder: SEAT, reviewer: SEAT };
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

let posts: { url: string; body: unknown }[];
let refuseAssignment: boolean;
let shown: Plan;
let workerDefaultsAvailable: boolean;
let workers: AgentDefaults;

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

const EDITS = "/api/projects/p1/plans/alpha/edits";

/** The plan's first item with one of its agents open to change. */
const openItem = async (role: string): Promise<HTMLElement> => {
  const item = await screen.findByTestId("plan-item");
  await openAgent(item, role);
  return item;
};

/** Opens the project defaults on a plan's page, and answers the fields of a role by its name. */
const openDefaults = async (): Promise<(role: string) => HTMLElement> => {
  start();
  await userEvent.click(await screen.findByRole("radio", { name: "Settings" }));
  const defaults = (await screen.findByRole("heading", { name: "Project defaults" })).closest("section");
  if (defaults === null) throw new Error("no project defaults section");
  await userEvent.click(await within(defaults).findByRole("button", { name: "Change" }));
  return (role) => within(defaults).getByRole("group", { name: role });
};

/** Picks one option in the field called `field`. */
const pick = async (item: HTMLElement, field: string, option: string) => {
  await userEvent.click(within(item).getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
};

let claudeModels: string[];
let modelChoices: ModelPreferences;

describe("the plan screen", () => {
  beforeEach(() => {
    posts = [];
    shown = PLAN;
    refuseAssignment = false;
    workerDefaultsAvailable = true;
    workers = WORKERS;
    claudeModels = ["opus"];
    modelChoices = { connections: {}, roles: {}, projects: {} };
    stubFetch(({ url, method, body }) => {
      if (url.includes("/permissions?")) return json(NO_PERMISSIONS);
      if (url.endsWith("/catalogs")) return json(NO_CATALOGS);
      if (url.endsWith("/labels")) return json(NO_LABELS);
      if (method === "POST") {
        posts.push({ url, body });
        if (url.endsWith("/edits") && refuseAssignment) return json({ error: "plan-not-saved" }, 409);
        if (url.endsWith("/agent-defaults")) {
          const { role, ...seat } = body as AgentSeat & { readonly role: SeatRole };
          workers = { ...workers, [role]: seat };
          return json({ agents: workers });
        }
        if (url.endsWith("/shifts")) return json({ outcome: "started", shiftId: "alpha-run" });
        return json({ plan: shown });
      }
      if (url.endsWith("/contract-templates")) return json(NO_TEMPLATES);
      if (url.includes("/settings?")) return json(settingsAnswer([]));
      if (url.startsWith("/api/councils")) return json({ councils: [] });
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", claudeModels));
      if (url === "/api/settings") return json({ settings: { models: modelChoices }, hasOwnBackground: false });
      if (url === "/api/agents/codex") return json(agentOf("codex", ["gpt-5"]));
      if (url.endsWith("/start-options")) return json({ branch: "main", branches: ["main", "shift/alpha"], settings: ["mina"], coordinator: workers.coordinator, changed: [] });
      if (url.endsWith("/work")) return json({ work: NO_WORK });
      if (url.endsWith("/agent-defaults")) {
        return workerDefaultsAvailable ? json({ agents: workers }) : json({ error: ERROR_CODES.internal }, HTTP_STATUS.internalError);
      }
      return json({ plan: shown });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("carries neither the words of a new item nor an open start to the page of another plan", async () => {
    const { router } = start();
    await screen.findByRole("heading", { name: "Alpha" });
    await act(() => router.navigate("/projects/p1/plans/beta"));
    await act(() => router.navigate("/projects/p1/plans/alpha"));
    await userEvent.click(await screen.findByRole("button", { name: "Add an item" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Title" }), "Only for Alpha");
    await userEvent.click(screen.getByRole("button", { name: "Start this plan" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    await act(() => router.navigate("/projects/p1/plans/beta"));
    expect(await screen.findByRole("button", { name: "Add an item" })).toBeInTheDocument();
    expect(screen.queryByDisplayValue("Only for Alpha")).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("says who an item takes from the plan's own lines, and who builds it when nobody is named", async () => {
    const [item] = PLAN.items;
    if (item === undefined) throw new Error("the plan has no item");
    shown = {
      ...PLAN,
      roles: { builder: null, review: [{ host: "codex", model: "gpt-5" }], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [{ host: "claude", model: "opus" }, { host: "antigravity" }] },
      items: [{ ...item, builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], assigned: { coordinator: 1, builder: 0, reviewer: 1, judge: 0 } }],
    };
    start();
    const roles = within(await screen.findByTestId("plan-item")).getByTestId("plan-item-roles");
    expect(roles).toHaveTextContent("BuilderThe Coordinator");
    await waitFor(() => { expect(roles).toHaveTextContent("Reviewerscodex · gpt-5"); });
    expect(roles).toHaveTextContent("Stand-in 1:claude · opus");
    expect(roles).toHaveTextContent("Stand-in 2:antigravity");
  });

  it("shows an item's text and the contract, and writes one changed line with the others as they were", async () => {
    start();
    expect(await screen.findByText(/Keep the contract\./)).toBeInTheDocument();
    const item = await openItem("Reviewer");
    expect(within(item).getByTestId("plan-item-body")).toHaveTextContent("Keep it short.");
    await pick(item, "Agent and model of Reviewer", "claude · opus");
    await waitFor(() => { expect(posts).toMatchObject([{ url: EDITS, body: { op: "agent", item: "aa11", at: "reviewer", to: { host: "claude", model: "opus" } } }]); });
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
    const listed = async (role: string): Promise<string[]> => {
      await openAgent(item, role);
      await userEvent.click(within(item).getByRole("combobox", { name: `Agent and model of ${role}` }));
      const all = (await screen.findAllByRole("option")).map((option) => option.textContent);
      await userEvent.keyboard("{Escape}");
      return all.filter((text) => text.startsWith("claude ·"));
    };
    // The builder follows the order of every picker; sonnet is turned off, so it is offered to neither.
    await waitFor(async () => { expect(await listed("Builder")).toEqual(["claude · haiku", "claude · opus"]); });
    expect(await listed("Reviewer")).toEqual(["claude · opus", "claude · haiku"]);
  });

  it("takes the first agent that fits what is typed on Enter", async () => {
    start();
    const item = await openItem("Reviewer");
    await userEvent.click(within(item).getByRole("combobox", { name: "Agent and model of Reviewer" }));
    await userEvent.keyboard("opus{Enter}");
    await waitFor(() => { expect(posts).toHaveLength(1); });
    expect(posts[0]?.body).toMatchObject({ op: "agent", at: "reviewer", to: { host: "claude", model: "opus" } });
  });

  it("says why a line was not written", async () => {
    refuseAssignment = true;
    start();
    const item = await openItem("Reviewer");
    await pick(item, "Agent and model of Reviewer", "claude · opus");
    expect(await within(item).findByText(/^Reviewer was not changed\. The plan was not saved/)).toBeInTheDocument();
  });

  it("offers to save a project default once it is changed, and takes it off again", async () => {
    const fieldsOf = await openDefaults();
    const coordinator = fieldsOf("Coordinator");
    expect(within(fieldsOf("Builder")).getByRole("button", { name: "Save" })).toBeDisabled();
    const save = within(coordinator).getByRole("button", { name: "Save" });
    expect(save).toBeDisabled();
    await userEvent.click(within(coordinator).getByRole("combobox", { name: "Coordinator" }));
    await userEvent.click(await screen.findByRole("option", { name: "codex · gpt-5" }));
    await userEvent.click(save);
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/agent-defaults", body: { role: "coordinator", host: "codex", connection: "", model: "gpt-5", effort: "" } }]); });
    expect(await within(coordinator).findByText("Saved")).toBeInTheDocument();
    expect(save).toBeDisabled();
    await userEvent.click(within(coordinator).getByRole("button", { name: "Clear Coordinator" }));
    await userEvent.click(save);
    await waitFor(() => { expect(posts[1]).toEqual({ url: "/api/projects/p1/agent-defaults", body: { role: "coordinator", host: "", connection: "", model: "", effort: "" } }); });
  });

  it("shows a project default's effort and keeps it when only the model changes", async () => {
    workers = { ...WORKERS, coordinator: { host: "claude", connection: "", model: "opus", effort: "high" } };
    claudeModels = ["opus", "haiku"];
    const coordinator = (await openDefaults())("Coordinator");
    expect(within(coordinator).getByRole("combobox", { name: "Effort of Coordinator" })).toHaveValue("high");
    await userEvent.click(within(coordinator).getByRole("combobox", { name: "Coordinator" }));
    await userEvent.click(await screen.findByRole("option", { name: "claude · haiku" }));
    await userEvent.click(within(coordinator).getByRole("button", { name: "Save" }));
    await waitFor(() => { expect(posts).toEqual([{ url: "/api/projects/p1/agent-defaults", body: { role: "coordinator", host: "claude", connection: "", model: "haiku", effort: "high" } }]); });
  });

  it("keeps the plan visible and retries when the project defaults cannot be loaded", async () => {
    workerDefaultsAvailable = false;
    start();
    expect(await screen.findByText(/Keep the contract\./)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("radio", { name: "Settings" }));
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
        body: { builder: null, review: [{ host: "codex", model: "gpt-5" }], fallback: [{ host: "claude" }, { host: "codex", model: "gpt-5" }] },
      });
    });
    expect(screen.getByText("Alpha")).toBeInTheDocument();
    await catalog.execute(clickCall("plan.start", { seat: "codex model gpt-5" }));
    await waitFor(() => { expect(posts[1]).toEqual({ url: "/api/projects/p1/shifts", body: { plan: "alpha", host: "codex", background: true, model: "gpt-5" } }); });
    await catalog.execute(clickCall("agents.set", { role: "reviewer", seat: "codex" }));
    await waitFor(() => { expect(posts[2]).toEqual({ url: "/api/projects/p1/agent-defaults", body: { role: "reviewer", host: "codex", connection: "", model: "", effort: "" } }); });
    expect(router.state.location.pathname).toBe("/projects/p1/plans/alpha");
  });
});
