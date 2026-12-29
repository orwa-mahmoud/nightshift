import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import type { BoardChange, BoardDetail, PlanChange, Proposal } from "@contracts/board";
import { BOARD_ERROR_CODES } from "@contracts/board";
import { AUTHORITY, PERSON_CLICK_HEADER, REQUESTER } from "@contracts/delegation";
import type { CouncilDetail } from "@contracts/council";
import type { Plan, PlanAgent, PlanItem } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, PLAN_PLACES } from "@contracts/plans";
import { leftToRight } from "@core/direction";
import { ActionCatalog } from "@shared/catalog/catalog";
import { clickCall } from "@shared/catalog/context";
import { focusManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { agentOf, overviewOf } from "../../../../test/agents";
import { holdRequests, stubFetch } from "../../../../test/fetch-stub";
import { renderWithProviders } from "../../../../test/render";
import { PlanPage } from "../PlanPage";
import { NOTHING_LACKS, NO_PARTS, NO_ROLES, planAgent } from "../../../../test/plans";

const AT = "2026-12-13T09:00:00Z";
const BOARD_URL = "/api/projects/p1/plans/alpha/board";
const ITEM: PlanItem = { id: "aa11", number: 1, title: "Keep this.", body: "", state: "open", builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: null, ...NO_PARTS, priority: null };
const PLAN: Plan = { key: "alpha", name: "Alpha", path: null, updated: null, contract: "# Alpha\n", gates: [], roles: NO_ROLES, items: [ITEM], record: null, ...NOTHING_LACKS };

const proposalOf = (id: string, title: string, position: number, overrides: Partial<Proposal> = {}): Proposal => ({
  id,
  title,
  scope: "idea",
  target: null,
  state: "open",
  stage: null,
  by: "owner",
  revisions: [{ number: 1, text: `${title}, first.`, by: "owner", planRevision: "rev-1", at: AT }],
  responses: [],
  routes: [],
  disagreement: false,
  workflow: null,
  position,
  acceptedRevision: null,
  itemId: null,
  combinedInto: null,
  saved: null,
  ...overrides,
});

const CACHE = proposalOf("p1", "Cache", 0, {
  stage: "review",
  revisions: [
    { number: 1, text: "Cache the list.", by: "owner", planRevision: "rev-1", at: AT },
    { number: 2, text: "Cache the list for a minute.", by: "c-ana", planRevision: "rev-1", at: AT },
  ],
  responses: [
    { participant: "c-ana", stage: "review", revision: 2, text: "Holds.", agrees: true, at: AT },
    { participant: "c-bo", stage: "review", revision: 2, text: "A minute is too long.", agrees: false, at: AT },
  ],
  disagreement: true,
  routes: [{ stage: "verify", to: ["c-ana", "c-bo"], mode: "independent", revision: 2, waiting: ["c-bo"], at: AT }],
});
const SEARCH = proposalOf("p2", "Search", 1);

const BOARD: BoardDetail = {
  revision: 7,
  projectId: "p1",
  planKey: "alpha",
  councilId: "c1",
  workflow: ["propose", "review", "revise", "approve", "dispatch"],
  proposals: [CACHE, SEARCH],
  planRevision: "rev-1",
  sequence: { order: [{ itemId: "aa11", number: 1, title: "Keep this.", after: [] }], cycles: [], unmet: [] },
  approved: null,
  dispatched: null,
};

const COUNCIL: CouncilDetail = {
  council: { id: "c1", projectId: "p1", planKey: "alpha", title: "Which store", createdAt: AT, busy: false },
  settings: {
    context: "changes",
    independentFirst: true,
    turns: [],
    pace: "together",
    autonomy: "collaborative",
    ownerDecides: [],
    editing: { mode: "one", editors: [] },
    verifying: { mode: "off", count: 0, verifiers: [] },
    warnAtTokens: null,
    budgetTokens: null,
  },
  participants: [
    { id: "c-ana", label: "Ana", seat: { host: "claude", connection: null, model: "opus", effort: null }, sessionId: "s-ana", groups: [], context: null, state: "idle", edits: true, usedTokens: null, character: { character: null, from: null } },
    { id: "c-bo", label: "Bo", seat: { host: "codex", connection: null, model: null, effort: null }, sessionId: "s-bo", groups: [], context: null, state: "idle", edits: false, usedTokens: null, character: { character: null, from: null } },
  ],
  entries: [],
  planRevision: "rev-1",
  capacity: { cpus: 8, running: {} },
};

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

let board: BoardDetail;
let council: CouncilDetail;
let plan: Plan;
/** The plan became a shift: neither it nor its board can be read any more. */
let isPlanGone: boolean;
/** The Coordinator the plan's shift would start on; null leaves that unread. */
let coordinator: PlanAgent | null;
let changes: BoardChange[];
/** Whether each change came as the person's own click. */
let clicked: boolean[];
let boardReads: number;
/** What the server answers a change with; by default it takes the change and moves the board's revision on. */
let answer: (change: BoardChange) => Response;

/** The server's side of a change the tests need to see land: approval, dispatch and accepting a proposal into the plan. */
const applied = (change: BoardChange): BoardDetail => {
  const next = { ...board, revision: board.revision + 1 };
  if (change.op === "approve") return { ...next, approved: { revision: change.planRevision, by: "owner", at: AT } };
  if (change.op === "dispatch") return { ...next, dispatched: { revision: change.planRevision, shift: "alpha-run", failure: null, at: AT } };
  if (change.op === "accept") {
    const accepted = board.proposals.find((proposal) => proposal.id === change.id);
    if (accepted === undefined) throw new Error(`no proposal ${change.id}`);
    plan = { ...plan, items: [...plan.items, { ...ITEM, id: "bb22", number: plan.items.length + 1, title: accepted.title }] };
    return { ...next, planRevision: "rev-2", proposals: board.proposals.map((proposal) => (proposal.id === change.id ? { ...proposal, state: "accepted", acceptedRevision: "rev-2", itemId: "bb22", saved: { holds: true, missing: [] } } : proposal)) };
  }
  return next;
};

const start = () => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter([{ path: "/projects/:projectId/plans/:planKey", element: <PlanPage /> }], { initialEntries: ["/projects/p1/plans/alpha?part=council"] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return { catalog };
};

const openBoard = async () => {
  await userEvent.click(await screen.findByRole("button", { name: "Open the board" }));
  return screen.findByTestId("board");
};

const card = async (id: string) => {
  const found = (await screen.findAllByTestId("board-proposal")).find((element) => element.dataset.proposal === id);
  if (found === undefined) throw new Error(`no proposal ${id} on screen`);
  return within(found);
};

const pick = async (name: string | RegExp, option: string) => {
  await userEvent.click(screen.getByRole("combobox", { name }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
};

const lastChange = () => changes.at(-1);

describe("the plan's proposal board", () => {
  beforeEach(() => {
    board = BOARD;
    council = COUNCIL;
    plan = PLAN;
    isPlanGone = false;
    coordinator = null;
    changes = [];
    clicked = [];
    boardReads = 0;
    answer = (change) => {
      board = applied(change);
      return json(board);
    };
    stubFetch(({ url, method, body, headers }) => {
      if (isPlanGone && method === "GET" && url.startsWith("/api/projects/p1/plans/alpha")) return json({ error: ERROR_CODES.notFound }, HTTP_STATUS.notFound);
      if (coordinator !== null && url === "/api/projects/p1/plans/alpha/agents") return json({ agents: [coordinator], misread: [] });
      if (url === BOARD_URL) {
        if (method === "POST") {
          const change = body as BoardChange;
          changes.push(change);
          clicked.push(headers.get(PERSON_CLICK_HEADER) === "1");
          return answer(change);
        }
        boardReads += 1;
        return json(board);
      }
      if (url === "/api/councils/c1") return json(council);
      if (url.startsWith("/api/councils")) return json({ councils: [COUNCIL.council] });
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url === "/api/agents") return json(overviewOf(["claude", "codex"]));
      if (url === "/api/agents/claude") return json(agentOf("claude", ["opus"]));
      if (url === "/api/agents/codex") return json(agentOf("codex", ["gpt-5"]));
      if (url === "/api/settings") return json({ settings: { models: { connections: {}, roles: {}, projects: {} } }, hasOwnBackground: false });
      if (url.endsWith("/agent-defaults")) return json({ agents: { coordinator: { host: "claude", model: "opus", effort: "" }, builder: { host: "", model: "", effort: "" }, reviewer: { host: "", model: "", effort: "" } } });
      if (url === "/api/projects/p1/plans/alpha") return json({ plan });
      return json({ error: ERROR_CODES.notFound }, HTTP_STATUS.notFound);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("moves a plan item by hand from the plan revision the board shows, keeping its id", async () => {
    plan = { ...PLAN, items: [ITEM, { ...ITEM, id: "bb22", number: 2, title: "Then this." }] };
    start();
    await openBoard();
    await userEvent.click(await screen.findByRole("button", { name: "Move Keep this. one place later" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "moveItem", itemId: "aa11", to: 1, planRevision: "rev-1", boardRevision: 7 }); });
    expect(screen.getByRole("button", { name: "Move Keep this. one place earlier" })).toBeDisabled();
  });

  it("orders an item without an id with the others, and moves it by its place", async () => {
    plan = { ...PLAN, items: [{ ...ITEM, id: null, title: "Unnamed." }, { ...ITEM, number: 2 }] };
    start();
    await openBoard();
    await userEvent.click(await screen.findByRole("button", { name: "Move Keep this. one place earlier" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "moveItem", itemId: "aa11", to: 0, planRevision: "rev-1", boardRevision: 7 }); });
    await userEvent.click(screen.getByRole("button", { name: "Move Unnamed. one place later" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "moveItem", itemId: "1", to: 1, planRevision: "rev-1", boardRevision: 8 }); });
  });

  it("combines proposals of one kind only, and keeps what was typed while the picks change", async () => {
    board = { ...BOARD, proposals: [CACHE, proposalOf("p2", "Rules", 1, { scope: "plan" }), proposalOf("p3", "Search", 2)] };
    start();
    await openBoard();
    const tick = async (id: string, title: string) => { await userEvent.click((await card(id)).getByRole("checkbox", { name: `Pick ${title} to combine` })); };
    await tick("p1", "Cache");
    expect(screen.getByText("Pick one more proposal to combine it with.")).toBeInTheDocument();
    await tick("p2", "Rules");
    await userEvent.type(screen.getByRole("textbox", { name: "Title of the combined proposal" }), "Fast list");
    await userEvent.type(screen.getByRole("textbox", { name: "Text of the combined proposal" }), "Both together.");
    expect(screen.getByText(/Only proposals of one kind are combined/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Combine" })).toBeDisabled();
    await tick("p2", "Rules");
    await tick("p3", "Search");
    await userEvent.click(screen.getByRole("button", { name: "Combine" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "combine", ids: ["p1", "p3"], title: "Fast list", text: "Both together.", boardRevision: 7 }); });
  });

  it("routes a proposal only to those still in the council when it is sent", async () => {
    start();
    await openBoard();
    const cache = await card("p1");
    await userEvent.click(cache.getByRole("button", { name: "Route Cache" }));
    await pick("Participants", "Bo");
    await pick("Participants", "Ana");
    council = { ...COUNCIL, participants: COUNCIL.participants.filter((participant) => participant.id !== "c-bo") };
    act(() => { focusManager.setFocused(false); focusManager.setFocused(true); });
    await waitFor(() => { expect(screen.queryByText("Bo")).toBeNull(); });
    await userEvent.click(cache.getByRole("button", { name: "Send the latest revision" }));
    await waitFor(() => { expect(lastChange()).toMatchObject({ op: "route", to: ["c-ana"] }); });
  });

  it("keeps a revision that is being written while its panel and the board are closed", async () => {
    start();
    await openBoard();
    const search = await card("p2");
    await userEvent.click(search.getByRole("button", { name: "Revise Search" }));
    await userEvent.type(search.getByRole("textbox", { name: "New revision of Search" }), " Better.");
    await userEvent.click(search.getByRole("button", { name: "Revise Search" }));
    await userEvent.click(screen.getByRole("button", { name: "Close the board" }));
    await userEvent.click(screen.getByRole("button", { name: "Open the board" }));
    await userEvent.click(search.getByRole("button", { name: "Revise Search" }));
    expect(search.getByRole("textbox", { name: "New revision of Search" })).toHaveValue("Search, first. Better.");
  });

  it("asks before a proposal leaves the board with a revision that is not saved", async () => {
    start();
    await openBoard();
    const search = await card("p2");
    await userEvent.click(search.getByRole("button", { name: "Revise Search" }));
    await userEvent.type(search.getByRole("textbox", { name: "New revision of Search" }), " Better.");
    await userEvent.click(search.getByRole("button", { name: "Accept into the plan" }));
    const question = await screen.findByRole("dialog");
    expect(changes).toEqual([]);
    await userEvent.click(within(question).getByRole("button", { name: "Cancel" }));
    expect(search.getByRole("textbox", { name: "New revision of Search" })).toHaveValue("Search, first. Better.");
    await userEvent.click(search.getByRole("button", { name: "Save the revision" }));
    await waitFor(() => { expect(changes).toEqual([expect.objectContaining({ op: "revise", id: "p2", text: "Search, first. Better." })]); });
  });

  it("takes no words into a proposal or a revision while it is on its way, so none are dropped when it is answered", async () => {
    start();
    await openBoard();
    const release = holdRequests("POST");
    const add = within(screen.getByTestId("board-add"));
    const text = add.getByRole("textbox", { name: /^Proposal/ });
    await userEvent.type(add.getByRole("textbox", { name: "Title" }), "Export");
    await userEvent.type(text, "Add a CSV export.");
    await userEvent.click(add.getByRole("button", { name: "Put on the board" }));
    await userEvent.type(text, " And a print view.");
    expect(text).toHaveValue("Add a CSV export.");
    release();
    await waitFor(() => { expect(text).toHaveValue(""); });
    const releaseRevision = holdRequests("POST");
    const search = await card("p2");
    await userEvent.click(search.getByRole("button", { name: "Revise Search" }));
    const revision = search.getByRole("textbox", { name: "New revision of Search" });
    await userEvent.type(revision, " Better.");
    await userEvent.click(search.getByRole("button", { name: "Save the revision" }));
    await userEvent.type(revision, " Faster.");
    expect(revision).toHaveValue("Search, first. Better.");
    releaseRevision();
    await waitFor(() => { expect(lastChange()).toMatchObject({ op: "revise", text: "Search, first. Better." }); });
  });

  it("dispatches on the project's Coordinator as it is, and says which shift the plan became", async () => {
    const fromProject = <T,>(value: T) => ({ value, from: ASSIGNMENT_ORIGINS.project });
    coordinator = planAgent(PLAN_PLACES.coordinator, "codex", { host: fromProject("codex"), model: fromProject("gpt-5"), effort: fromProject("high") });
    board = { ...BOARD, approved: { revision: "rev-1", by: "owner", at: AT } };
    answer = (change) => {
      isPlanGone = true;
      return json(applied(change));
    };
    start();
    await openBoard();
    const dispatch = screen.getByRole("button", { name: "Dispatch the approved plan" });
    await waitFor(() => { expect(dispatch).toBeEnabled(); });
    await userEvent.click(dispatch);
    await waitFor(() => { expect(lastChange()).toEqual({ op: "dispatch", planRevision: "rev-1", host: "codex", model: "gpt-5", effort: "high", boardRevision: 7 }); });
    // The plan left this page for its shift, and the page says so.
    const gone = within(await screen.findByTestId("plan-gone"));
    expect(gone.getByRole("link", { name: "alpha-run" })).toHaveAttribute("href", "/projects/p1/shifts/alpha-run");
  });

  it("sends each change the screen makes as its op, from the board revision it shows", async () => {
    start();
    await openBoard();

    const add = within(screen.getByTestId("board-add"));
    await userEvent.type(add.getByRole("textbox", { name: "Title" }), "Export");
    await userEvent.type(add.getByRole("textbox", { name: /^Proposal/ }), "Add a CSV export.");
    await userEvent.click(add.getByRole("button", { name: "Put on the board" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "add", title: "Export", text: "Add a CSV export.", scope: "idea", boardRevision: 7 }); });

    let cache = await card("p1");
    await userEvent.click(cache.getByRole("button", { name: "Revise Cache" }));
    const revision = cache.getByRole("textbox", { name: "New revision of Cache" });
    await userEvent.clear(revision);
    await userEvent.type(revision, "Cache the list for ten seconds.");
    await userEvent.click(cache.getByRole("button", { name: "Save the revision" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "revise", id: "p1", text: "Cache the list for ten seconds.", boardRevision: 8 }); });

    cache = await card("p1");
    await userEvent.click(cache.getByRole("button", { name: "Route Cache" }));
    // The stage it is routed for starts at the one after where it stands: review, then revise.
    expect(cache.getByRole("combobox", { name: "Stage Cache is routed for" })).toHaveValue("Revise");
    await pick("Participants", "Bo");
    await pick("Participants", "Ana");
    await pick("How Cache is routed", "One after another");
    await userEvent.click(cache.getByRole("button", { name: "Send the latest revision" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "route", id: "p1", stage: "revise", to: ["c-bo", "c-ana"], mode: "ordered", boardRevision: 9 }); });

    await userEvent.click(cache.getByRole("button", { name: "Move Cache later" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "move", id: "p1", to: 1, boardRevision: 10 }); });

    await userEvent.click(cache.getByRole("button", { name: "Keep for later" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "state", id: "p1", state: "later", boardRevision: 11 }); });

    await userEvent.click(screen.getByRole("button", { name: "Take Propose (1) out of the board" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "workflow", stages: ["review", "revise", "approve", "dispatch"], boardRevision: 12 }); });

    await userEvent.click(cache.getByRole("button", { name: "Stages of Cache" }));
    await pick("Stage to add to Cache", "Verify");
    await userEvent.click(cache.getByRole("button", { name: "Add the stage" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "workflow", id: "p1", stages: ["propose", "review", "revise", "approve", "dispatch", "verify"], boardRevision: 13 }); });

    await userEvent.click(cache.getByRole("checkbox", { name: "Pick Cache to combine" }));
    await userEvent.click((await card("p2")).getByRole("checkbox", { name: "Pick Search to combine" }));
    const combine = within(await screen.findByTestId("board-combine"));
    await userEvent.type(combine.getByRole("textbox", { name: "Title of the combined proposal" }), "Fast list");
    await userEvent.type(combine.getByRole("textbox", { name: "Text of the combined proposal" }), "Cache and search together.");
    await userEvent.click(combine.getByRole("button", { name: "Combine" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "combine", ids: ["p1", "p2"], title: "Fast list", text: "Cache and search together.", boardRevision: 14 }); });

    await userEvent.click((await card("p2")).getByRole("button", { name: "Set aside" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "state", id: "p2", state: "set-aside", boardRevision: 15 }); });

    await userEvent.click(screen.getByRole("button", { name: "Approve the plan for launch" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "approve", planRevision: "rev-1", boardRevision: 16 }); });
    await pick("Agent the shift starts on", "codex · gpt-5");
    await userEvent.click(screen.getByRole("button", { name: "Dispatch the approved plan" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "dispatch", planRevision: "rev-1", host: "codex", model: "gpt-5", boardRevision: 17 }); });
    expect(clicked.at(-1)).toBe(true);
    expect(await within(screen.getByTestId("board-dispatched")).findByRole("link", { name: "alpha-run" })).toHaveAttribute("href", "/projects/p1/shifts/alpha-run");
    expect(changes).toHaveLength(11);
  });

  it("takes the part of the plan a proposal is about from the plan's own headings and items", async () => {
    plan = { ...PLAN, sections: [{ heading: "Shift contract", text: "- Work.", revision: "s1" }] };
    board = { ...BOARD, proposals: [proposalOf("p1", "Cache", 0, { scope: "section", target: "aa11" }), proposalOf("p2", "Search", 1, { scope: "section", target: "zz99" })] };
    start();
    await openBoard();
    // An item reads by its title, and one the plan lost is said to be gone.
    expect((await card("p1")).getByText(/About 1\. Keep this\./)).toBeInTheDocument();
    expect((await card("p2")).getByText(/About zz99, which the plan no longer has/)).toBeInTheDocument();

    await userEvent.type(screen.getByRole("textbox", { name: "Title" }), "Care");
    await userEvent.type(screen.getByRole("textbox", { name: /^Proposal/ }), "Work with care.");
    await pick("About", "Section");
    const put = screen.getByRole("button", { name: "Put on the board" });
    await userEvent.type(screen.getByRole("combobox", { name: "Heading or item" }), "Shift contrat");
    expect(screen.getByText("The plan has no heading or item called that.")).toBeInTheDocument();
    expect(put).toBeDisabled();
    await userEvent.clear(screen.getByRole("combobox", { name: "Heading or item" }));
    await userEvent.click(await screen.findByRole("option", { name: "1. Keep this." }));
    await userEvent.click(put);
    await waitFor(() => { expect(lastChange()).toEqual({ op: "add", title: "Care", text: "Work with care.", scope: "section", target: "aa11", boardRevision: 7 }); });
  });

  it("lets the assistant make the same changes through the catalog", async () => {
    const { catalog } = start();
    await openBoard();
    const run = async (key: string, args: Record<string, unknown>) => {
      const receipt = await catalog.execute(clickCall(key, args));
      expect(receipt.status, `${key}: ${receipt.detail ?? ""}`).toBe("executed");
      return lastChange();
    };
    expect(await run("board.add", { title: "Whole plan", text: "Check it against the goals.", scope: "plan" })).toEqual({ op: "add", title: "Whole plan", text: "Check it against the goals.", scope: "plan", boardRevision: 7 });
    expect(await run("board.route", { id: "p1", stage: "challenge", to: ["c-ana", "c-bo"], mode: "independent" })).toEqual({ op: "route", id: "p1", stage: "challenge", to: ["c-ana", "c-bo"], mode: "independent", boardRevision: 8 });
    expect(await run("board.workflow", { id: "p2", stages: null })).toEqual({ op: "workflow", id: "p2", stages: null, boardRevision: 9 });
    expect(await run("board.workflow", { stages: [] })).toEqual({ op: "workflow", stages: [], boardRevision: 10 });
    expect(await run("board.move", { id: "p2", to: 0 })).toEqual({ op: "move", id: "p2", to: 0, boardRevision: 11 });
    expect(await run("board.approve", {})).toEqual({ op: "approve", planRevision: "rev-1", boardRevision: 12 });
    expect(await run("board.dispatch", { seat: "claude model opus" })).toEqual({ op: "dispatch", planRevision: "rev-1", host: "claude", model: "opus", boardRevision: 13 });
    const refused = await catalog.execute(clickCall("board.state", { id: "p1", state: "accepted" }));
    expect(refused.status).not.toBe("executed");
    expect(changes).toHaveLength(7);
  });

  it("shows the plan and the board agreeing once a proposal is accepted, with the item there once", async () => {
    start();
    await openBoard();
    expect(screen.getAllByTestId("plan-item")).toHaveLength(1);
    await userEvent.click((await card("p2")).getByRole("button", { name: "Accept into the plan" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "accept", id: "p2", planRevision: "rev-1", boardRevision: 7 }); });

    // The plan is read again and holds the accepted proposal as one new item.
    await waitFor(() => { expect(screen.getAllByTestId("plan-item")).toHaveLength(2); });
    expect(screen.getAllByTestId("plan-item").filter((item) => item.textContent.includes("Search"))).toHaveLength(1);
    // On the board it has left the open proposals for those apart.
    const apart = within(screen.getByTestId("board-apart"));
    expect(apart.getByTestId("board-saved")).toHaveTextContent("The plan as saved still holds it.");
    expect(within(screen.getByTestId("board-proposals")).queryByText("Search")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Approve the plan for launch" })).toBeEnabled();
  });

  it("takes a refusal off the card once a new revision answers it", async () => {
    answer = () => json({ error: ERROR_CODES.invalidRequest, detail: "the text to find is not in the plan" }, HTTP_STATUS.badRequest);
    start();
    await openBoard();
    const search = await card("p2");
    await userEvent.click(search.getByRole("button", { name: "Accept into the plan" }));
    expect(await search.findByText(/the text to find is not in the plan/)).toBeInTheDocument();
    answer = (change) => json(applied(change));
    await userEvent.click(search.getByRole("button", { name: "Revise Search" }));
    await userEvent.type(search.getByRole("textbox", { name: "New revision of Search" }), " Better.");
    await userEvent.click(search.getByRole("button", { name: "Save the revision" }));
    await waitFor(() => { expect(search.queryByText(/the text to find is not in the plan/)).not.toBeInTheDocument(); });
  });

  it("shows the board as it stands when a change was made from an older one", async () => {
    const standing: BoardDetail = { ...BOARD, revision: 9, proposals: [CACHE, SEARCH, proposalOf("p3", "Retry", 2, { by: "c-bo" })] };
    answer = () => json({ error: BOARD_ERROR_CODES.boardChanged, board: standing }, HTTP_STATUS.conflict);
    start();
    await openBoard();
    await userEvent.click((await card("p1")).getByRole("button", { name: "Set aside" }));
    expect(await screen.findByText("The board changed since you last read it. It now shows as it stands; make your change again.")).toBeInTheDocument();
    expect(lastChange()).toEqual({ op: "state", id: "p1", state: "set-aside", boardRevision: 7 });
    // The refusal carries the board: it is shown without reading it again, and the next change is made from it.
    const retry = await card("p3");
    expect(retry.getByText("Put on the board by Bo")).toBeInTheDocument();
    expect(screen.getByTestId("board")).toHaveAttribute("data-revision", "9");
    expect(boardReads).toBe(1);
    answer = (change) => {
      board = applied(change);
      return json(board);
    };
    await userEvent.click((await card("p1")).getByRole("button", { name: "Set aside" }));
    await waitFor(() => { expect(lastChange()).toEqual({ op: "state", id: "p1", state: "set-aside", boardRevision: 9 }); });
  });

  it("highlights a disagreement, and flags cycles, unmet dependencies and a plan changed since its approval", async () => {
    board = {
      ...BOARD,
      planRevision: "rev-3",
      approved: { revision: "rev-1", by: "owner", at: AT },
      sequence: {
        order: [{ itemId: "aa11", number: 1, title: "Keep this.", after: [3, 4] }],
        cycles: [[3, 4]],
        unmet: [{ item: 5, waitsFor: 9, later: false }, { item: 3, waitsFor: 4, later: true }],
      },
    };
    const changesSince: PlanChange[] = [{ kind: "added", itemId: "n6", title: "Ship the export" }, { kind: "edited", itemId: "aa11", title: "Keep this." }];
    answer = () => json({ error: BOARD_ERROR_CODES.approvalOutdated, board, changes: changesSince }, HTTP_STATUS.conflict);
    start();
    await openBoard();
    const cache = await card("p1");
    expect(cache.getByText("Disagreement")).toBeInTheDocument();
    expect(cache.getByTestId("board-route-waiting")).toHaveTextContent("Revision 2 routed for Verify to Ana, Bo; waiting on Bo");
    // Where each participant stands reads on the card itself.
    expect(cache.getByTestId("board-answers")).toHaveTextContent("Ana · Supports itBo · Does not support it");
    await userEvent.click(cache.getByRole("button", { name: "Revisions and answers of Cache" }));
    const columns = screen.getAllByTestId("board-revision");
    expect(columns.map((column) => column.dataset.revision)).toEqual(["1", "2"]);
    expect(columns[1]).toHaveAttribute("data-flag", "disagrees");
    expect(within(columns[1] ?? document.body).getAllByTestId("board-response").map((response) => response.dataset.flag)).toEqual(["agrees", "disagrees"]);

    const problems = screen.getAllByTestId("board-sequence-problem");
    expect(problems[0]).toHaveTextContent(`These items wait on one another in a circle: ${leftToRight("3 → 4 → 3")}`);
    expect(problems[1]).toHaveTextContent("Item 5 waits for item 9, which is not in the plan.");
    expect(problems[2]).toHaveTextContent("Item 3 waits for item 4, which comes after it.");
    expect(screen.getByTestId("board-sequence-item")).toHaveTextContent("1. Keep this.waits for 3, 4");

    expect(screen.getByTestId("board-changed-scope")).toHaveTextContent("The plan changed since its approval");
    await pick("Agent the shift starts on", "claude · opus");
    await userEvent.click(screen.getByRole("button", { name: "Dispatch the approved plan" }));
    expect(await screen.findByText(/The plan changed since you approved it, so nothing was dispatched/)).toBeInTheDocument();
    expect([...screen.getByTestId("board-plan-changes").querySelectorAll("li")].map((item) => item.textContent)).toEqual(["Item added: Ship the export", "Item edited: Keep this."]);
    expect(screen.queryByTestId("board-dispatched")).not.toBeInTheDocument();
    // Approving the plan as it stands answers the refusal, which goes with it.
    answer = (change) => json(applied(change));
    await userEvent.click(screen.getByRole("button", { name: "Approve the plan for launch" }));
    await waitFor(() => { expect(screen.queryByText(/so nothing was dispatched/)).not.toBeInTheDocument(); });
  });

  it("names the representative on a dispatch it makes, and makes none a review-only delegation does not allow", async () => {
    board = { ...BOARD, approved: { revision: "rev-1", by: "owner", at: AT } };
    const { catalog } = start();
    await openBoard();
    const ana = { onBehalf: { requester: REQUESTER, representative: "ana", delegation: null, agent: { sessionId: "s1", host: "claude", model: "opus" } }, projectId: "p1" };
    catalog.setAuthority(() => Promise.resolve({ authority: AUTHORITY.ask, delegation: "d-review", reason: "this delegation reviews only" }));
    const held = await catalog.execute({ key: "board.dispatch", args: { seat: "claude" }, idempotencyKey: "rep-1" }, ana);
    expect(held.status).not.toBe("executed");
    expect(changes).toEqual([]);
    catalog.setAuthority(() => Promise.resolve({ authority: AUTHORITY.run, delegation: "d-run", reason: "this delegation runs plans" }));
    const ran = await catalog.execute({ key: "board.dispatch", args: { seat: "claude" }, idempotencyKey: "rep-2" }, ana);
    expect(ran.status, ran.detail ?? "").toBe("executed");
    expect(changes).toEqual([{ op: "dispatch", planRevision: "rev-1", host: "claude", representative: "ana", boardRevision: 7 }]);
    // A representative's dispatch is not the person's click: the server weighs it against the delegations.
    expect(clicked).toEqual([false]);
  });
});
