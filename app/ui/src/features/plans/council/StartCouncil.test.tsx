import type { CouncilDetail, CouncilSummary } from "@contracts/council";
import type { Plan, AgentDefaults } from "@contracts/plans";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../../test/agents";
import { NO_CATALOGS, stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { PlanPage } from "../PlanPage";
import { NOTHING_LACKS, NO_ROLES, NO_WORK } from "../../../../test/plans";

const PLAN: Plan = { key: "alpha", name: "Alpha", path: null, updated: null, contract: "# Alpha\n", gates: [], roles: NO_ROLES, items: [], record: null, ...NOTHING_LACKS };
const SEAT = { host: "", connection: "", model: "", effort: "" };
const WORKERS: AgentDefaults = { coordinator: SEAT, builder: SEAT, reviewer: SEAT };
const summaryOf = (id: string, planKey: string, title: string): CouncilSummary => ({ id, projectId: "p1", planKey, title, createdAt: "2026-12-12T10:00:00Z", busy: false });
const DETAIL: CouncilDetail = {
  council: summaryOf("c9", "alpha", "Alpha council"),
  settings: {
    context: "changes",
    independentFirst: true,
    turns: [],
    pace: "together",
    autonomy: "collaborative",
    ownerDecides: ["architecture"],
    editing: { mode: "one", editors: [] },
    verifying: { mode: "others", count: 1, verifiers: [] },
    warnAtTokens: null,
    budgetTokens: null,
  },
  participants: [],
  entries: [],
  planRevision: null,
  capacity: { cpus: 8, running: {} },
};
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

let posts: { url: string; body: unknown }[];

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter(
    [
      { path: "/projects/:projectId/plans/:planKey", element: <PlanPage /> },
      { path: "/projects/:projectId/plans/:planKey/councils/:councilId", element: <p>The council</p> },
    ],
    { initialEntries: ["/projects/p1/plans/alpha?part=council"] },
  );
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return { catalog, router };
};

const pick = async (name: string, option: string) => {
  await userEvent.click(await screen.findByRole("combobox", { name }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
};

describe("starting a planning council from the plan", () => {
  beforeEach(() => {
    posts = [];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        posts.push({ url, body });
        return json(DETAIL, 201);
      }
      if (url.startsWith("/api/councils")) return json({ councils: [summaryOf("c1", "alpha", "Which store"), summaryOf("c2", "beta", "Another plan's council")], defaults: DETAIL.settings });
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus"]));
      if (url === "/api/agents/codex") return json(agentOf("codex", ["gpt-5"]));
      if (url === "/api/settings") return json({ settings: { models: { connections: {}, roles: {}, projects: {} } }, hasOwnBackground: false });
      if (url.endsWith("/catalogs")) return json(NO_CATALOGS);
      if (url.endsWith("/work")) return json({ work: NO_WORK });
      if (url.endsWith("/agent-defaults")) return json({ agents: WORKERS });
      return json({ plan: PLAN });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("lists only this plan's councils, each opening on its own page", async () => {
    const { router } = start();
    const list = await screen.findByTestId("council-list");
    expect(within(list).queryByText("Another plan's council")).not.toBeInTheDocument();
    await userEvent.click(within(list).getByRole("link", { name: "Which store" }));
    expect(router.state.location.pathname).toBe("/projects/p1/plans/alpha/councils/c1");
  });

  it("posts every seat picked, two on one agent included, and only the settings changed, then opens the council", async () => {
    const { router } = start();
    await userEvent.click(await screen.findByRole("button", { name: "Start a council" }));
    const dialog = await screen.findByTestId("start-council");
    await waitFor(async () => { await pick("Agent and model of participant 1", "claude · opus"); });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of participant 1" }), "Ana");
    await pick("Agent and model of participant 2", "claude · opus");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add a participant" }));
    await pick("Agent and model of participant 3", "codex · gpt-5");
    await userEvent.click(within(dialog).getByRole("button", { name: "Change: more options of participant 3" }));
    await userEvent.type(await within(dialog).findByRole("combobox", { name: "Groups of participant 3" }), "red{Enter}");
    await userEvent.click(within(dialog).getByRole("button", { name: "Change: How the council works" }));
    await pick("How many answer at a time", "One after another");
    const budget = within(dialog).getByRole("textbox", { name: /Stop a participant at/ });
    await userEvent.type(budget, "5000");
    await userEvent.tab();
    await userEvent.click(within(dialog).getByRole("button", { name: "Start the council" }));
    await waitFor(() => {
      expect(posts).toEqual([
        {
          url: "/api/councils",
          body: {
            projectId: "p1",
            planKey: "alpha",
            participants: [{ host: "claude", model: "opus", label: "Ana" }, { host: "claude", model: "opus" }, { host: "codex", model: "gpt-5", groups: ["red"] }],
            settings: { pace: "sequential", budgetTokens: 5000 },
          },
        },
      ]);
    });
    await waitFor(() => { expect(router.state.location.pathname).toBe("/projects/p1/plans/alpha/councils/c9"); });
  });

  it("starts a council for the assistant with the participants and settings it names", async () => {
    const { catalog, router } = start();
    await screen.findByTestId("council-list");
    const refused = await catalog.execute(clickCall("council.start", { participants: [] }));
    expect(refused).toMatchObject({ status: "failed", detail: "participants must be a list of at least one participant" });
    expect(posts).toEqual([]);
    const receipt = await catalog.execute(clickCall("council.start", { participants: [{ host: "codex", label: "Cy", context: "transcript" }], settings: { autonomy: "manual" } }));
    expect(receipt.status).toBe("executed");
    expect(posts).toEqual([{ url: "/api/councils", body: { projectId: "p1", planKey: "alpha", participants: [{ host: "codex", label: "Cy", context: "transcript" }], settings: { autonomy: "manual" } } }]);
    expect(router.state.location.pathname).toBe("/projects/p1/plans/alpha/councils/c9");
  });
});
