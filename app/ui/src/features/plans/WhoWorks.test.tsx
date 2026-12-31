import type { PlanEdit, PlanWork, PlanWorkChange } from "@contracts/plans";
import { ITEM_STATES } from "@contracts/plans";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, connectionOf, modelOf, overviewOf } from "../../../test/agents";
import { NO_CATALOGS, NO_LABELS, stubFetch } from "../../../test/fetch-stub";
import { NOTHING_LACKS, NO_PARTS, NO_ROLES, NO_TEMPLATES } from "../../../test/plans";
import { openEvery } from "../../../test/item-lines";
import { settingsAnswer } from "../../../test/rule-settings";
import { renderWithProviders } from "../../../test/render";
import { PLAN_ACTIONS } from "./action-keys";
import { PlanActions } from "./PlanActions";
import { PlanPage } from "./PlanPage";

const item = (number: number, id: string) => ({ id, number, title: `Note ${id}.`, body: "", state: ITEM_STATES.open, builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: null, priority: null, ...NO_PARTS });

const WORK: PlanWork = {
  order: {
    items: [
      { number: 1, waitsFor: [], files: ["a.md"], shares: [] },
      { number: 2, waitsFor: [], files: ["b.md"], shares: [] },
      { number: 3, waitsFor: [], files: ["index.md"], shares: [{ with: 4, files: ["index.md"] }] },
      { number: 4, waitsFor: [], files: ["index.md"], shares: [{ with: 3, files: ["index.md"] }] },
      { number: 5, waitsFor: [1, 4], files: [], shares: [] },
    ],
    together: [1, 2],
    inTurn: [[3, 4]],
    waiting: [5],
    unclear: [],
  },
  history: [
    { seat: { host: "claude", model: "opus" }, items: 4, done: 4, sentBack: 1, seconds: 540, enough: true },
    { seat: { host: "codex", model: "gpt-5" }, items: 1, done: 1, sentBack: 0, seconds: null, enough: false },
  ],
  suggestions: [
    { item: "i1aa", number: 1, seat: { host: "claude", model: "opus" }, why: "It is short and a test checks it.", files: ["a.md"] },
    { item: "i2bb", number: 2, seat: null, why: "It does not say how it is checked.", files: [] },
  ],
  asksFirst: [],
};

let edits: PlanEdit[];
let changes: PlanWorkChange[];

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter([{ path: "/projects/:projectId/plans/:planKey", element: <><PlanActions /><PlanPage /></> }], { initialEntries: ["/projects/p1/plans/notes"] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return catalog;
};

/** Opens how the items are worked from its line at the top of the page. */
const openOrder = async () => { await userEvent.click(within(await screen.findByTestId("who-works-line")).getByRole("button")); };

describe("who works on what in a plan", () => {
  beforeEach(() => {
    edits = [];
    changes = [];
    const plan = { key: "notes", name: "Notes", path: null, contract: "", gates: [], roles: NO_ROLES, record: null, ...NOTHING_LACKS, team: { coordinator: { host: "claude", model: "opus", effort: "high" }, onlyDirects: false, builders: { atOnce: 2, seats: [{ count: 2, seat: { host: "codex", model: "gpt-5" } }] }, commits: { value: "builders", source: "built-in" } }, items: [1, 2, 3, 4, 5].map((n) => item(n, `i${String(n)}${"abcde".charAt(n - 1).repeat(2)}`)) };
    stubFetch(({ url, method, body }) => {
      if (url.endsWith("/work")) {
        if (method === "POST") changes.push(body as PlanWorkChange);
        return Response.json({ work: WORK });
      }
      if (url.endsWith("/edits")) {
        edits.push(body as PlanEdit);
        return Response.json({ plan, itemId: null });
      }
      if (url.endsWith("/contract-templates")) return Response.json(NO_TEMPLATES);
      if (url.includes("/settings?")) return Response.json(settingsAnswer([]));
      if (url.startsWith("/api/councils")) return Response.json({ councils: [] });
      if (url === "/api/projects") return Response.json({ listPath: "", projects: [] });
      if (url === "/api/agents") return Response.json(overviewOf(["claude", "codex", "cursor"]));
      if (url === "/api/agents/claude") return Response.json(agentOf("claude", ["opus"]));
      if (url === "/api/agents/codex") return Response.json({ ...agentOf("codex", ["gpt-5"]), connection: "none" });
      if (url === "/api/agents/cursor") return Response.json(agentOf("cursor", [], { connections: [connectionOf("sign-in", { models: ["low", "high"].map((effort) => modelOf(`grok-${effort}`, { carriedEffort: effort })) })] }));
      if (url.endsWith("/agent-defaults")) return Response.json({ agents: { coordinator: { host: "" }, builder: { host: "" }, reviewer: { host: "" } } });
      if (url.endsWith("/catalogs")) return Response.json(NO_CATALOGS);
      if (url.endsWith("/labels")) return Response.json(NO_LABELS);
      return Response.json({ plan });
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("says what can run at once, what goes in turn and over which file, and what waits for what", async () => {
    start();
    await openOrder();
    const lines = within(await screen.findByTestId("plan-order")).getAllByTestId("order-line");
    expect(lines.map((line) => (/\d[\d, ]*/.exec(line.textContent))?.[0])).toEqual(["1, 2", "3, 4", "5"]);
    expect(lines[1]).toHaveTextContent("index.md");
    expect(lines[2]).toHaveTextContent("1, 4");
    const earlier = screen.getByTestId("plan-history");
    expect(earlier).toHaveTextContent("4 of 4 done");
    expect(earlier).not.toHaveTextContent("gpt-5");
  });

  it("takes one suggestion or lets one go, and offers nothing to use where there was not enough to tell", async () => {
    start();
    const [first, second] = await screen.findAllByTestId("item-suggestion");
    if (first === undefined || second === undefined) throw new Error("two suggestions are expected");
    expect(first).toHaveTextContent("It is short and a test checks it.");
    await userEvent.click(within(first).getByRole("button", { name: "Use it" }));
    expect(within(second).queryByRole("button", { name: "Use it" })).toBeNull();
    await userEvent.click(within(second).getByRole("button", { name: "Ignore" }));
    await waitFor(() => { expect(changes).toEqual([{ op: "accept", items: ["i1aa"] }, { op: "ignore", items: ["i2bb"] }]); });
  });

  it("writes one more Builder on the plan and leaves the others out of it", async () => {
    start();
    await openEvery("Builders");
    const seats = await screen.findByTestId("builder-seats");
    await userEvent.click(within(seats).getByRole("combobox", { name: "Add a Builder" }));
    await userEvent.click(await screen.findByRole("option", { name: /opus/ }));
    await waitFor(() => { expect(edits).toEqual([{ op: "agent", at: "any-builder", to: { host: "claude", model: "opus" } }]); });
  });

  it("has the Coordinator only direct its Builders", async () => {
    start();
    await openEvery("Builders");
    await userEvent.click(await screen.findByRole("combobox", { name: "What the Coordinator does" }));
    await userEvent.click(await screen.findByRole("option", { name: "Only directs" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "team", onlyDirects: true }]); });
  });

  it("asks before switching the Builders off takes the ones it names out of the plan", async () => {
    start();
    await openEvery("Builders");
    const switchOff = async () => {
      await userEvent.click(within(await screen.findByTestId("builders-fields")).getByRole("combobox", { name: "Builders" }));
      await userEvent.click(await screen.findByRole("option", { name: "None: the Coordinator builds" }));
      return screen.findByRole("dialog", { name: "Take named agents out?" });
    };
    const first = await switchOff();
    expect(first).toHaveTextContent("Builder for any item, 1");
    await userEvent.click(within(first).getByRole("button", { name: "Cancel" }));
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(edits).toEqual([]);
    await userEvent.click(within(await switchOff()).getByRole("button", { name: "Take them out" }));
    await waitFor(() => { expect(edits).toEqual([{ op: "at-once", atOnce: 0 }]); });
  });

  it("keeps an agent to the models that are signed in and on, and reads a team as it says it", async () => {
    const catalog = start();
    await screen.findByTestId("who-works-line");
    await waitFor(async () => { expect((await catalog.execute(clickCall(PLAN_ACTIONS.work, { projectId: "p1", planKey: "notes" }))).result).toMatchObject({ models: { claude: expect.arrayContaining([expect.objectContaining({ model: "opus" })]) as unknown } }); });
    const suggest = (seat: string) => catalog.execute(clickCall(PLAN_ACTIONS.suggest, { projectId: "p1", planKey: "notes", items: [{ item: 3, seat, why: "It is hard." }] }));
    expect((await suggest("codex model gpt-5")).status).toBe(RECEIPT_STATUSES.failed);
    expect(changes).toEqual([]);
    expect((await suggest("claude model opus effort high")).status).toBe(RECEIPT_STATUSES.executed);
    expect(changes).toEqual([{ op: "suggest", items: [{ item: 3, seat: { host: "claude", model: "opus", effort: "high" }, why: "It is hard.", files: [] }] }]);
    await catalog.execute(clickCall(PLAN_ACTIONS.team, { projectId: "p1", planKey: "notes", coordinator: null, builders: { atOnce: 1, seats: [{ count: 1, seat: "claude model opus" }] } }));
    expect(edits).toEqual([{ op: "team", coordinator: null, builders: { atOnce: 1, seats: [{ count: 1, seat: { host: "claude", model: "opus" } }] } }]);
    await catalog.execute(clickCall(PLAN_ACTIONS.team, { projectId: "p1", planKey: "notes", coordinator: "cursor model grok effort high" }));
    expect(edits.at(-1)).toEqual({ op: "team", coordinator: { host: "cursor", model: "grok-high" } });
    const before = edits.length;
    expect((await catalog.execute(clickCall(PLAN_ACTIONS.team, { projectId: "p1", planKey: "notes", coordinator: "cursor model Grok high" }))).status).toBe(RECEIPT_STATUSES.failed);
    expect(edits).toHaveLength(before);
    const unlisted = await catalog.execute(clickCall(PLAN_ACTIONS.team, { projectId: "p1", planKey: "notes", coordinator: "cursor model grok-9" }));
    expect(edits.at(-1)).toEqual({ op: "team", coordinator: { host: "cursor", model: "grok-9" } });
    expect(unlisted).toMatchObject({ status: RECEIPT_STATUSES.executed, result: { notes: [expect.stringContaining('"model":"grok"') as unknown] } });
  });
});
