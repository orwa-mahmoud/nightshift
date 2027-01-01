import type { ShiftDetail } from "@contracts/shifts";
import { MODEL_RUNS, DIFF_PROBLEMS, ITEM_STATES, MESSAGE_SENDERS, RECEIPT_KINDS, SHIFT_PLACES, AGENT_ROLES, PAUSE_REASONS, SHIFT_STATES, WAITING_CHANGES } from "@contracts/shifts";
import { ERROR_CODES, HTTP_STATUS } from "@contracts/api";
import { PERSON_CLICK_HEADER } from "@contracts/delegation";
import { PLAN_PATHS } from "@contracts/plans";
import type { TimelineEvent } from "@contracts/timeline";
import { LEAVE_REASONS, TIMELINE_KINDS } from "@contracts/timeline";
import { fillPath } from "@shared/api/paths";
import { ActionCatalog } from "@shared/catalog/catalog";
import { useQueryClient } from "@tanstack/react-query";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { stubFetch } from "../../../test/fetch-stub";
import { ruleSetting } from "../../../test/rule-settings";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { ShiftPage } from "./ShiftPage";

const SHIFT: ShiftDetail = {
  id: "tidy-logs",
  place: SHIFT_PLACES.live,
  archive: null,
  filedOn: null,
  role: AGENT_ROLES.coordinator,
  number: null,
  parentId: null,
  itemId: null,
  state: SHIFT_STATES.armed,
  title: "Tidy the logs",
  open: 1,
  ticked: 1,
  stopped: 0,
  closed: 0,
  openItemId: "r0un",
  tokens: { input: 500, cacheWrite: 0, cacheRead: 0, output: 200, reasoning: 0 },
  models: [{ host: "claude", connection: null, model: "claude-haiku" }],
  time: { workingSeconds: 1800, pausedSeconds: 0 }, itemTitles: [], pause: null, leaves: null, carried: [],
  items: [
    { number: 1, id: "t1dy", title: "Drop empty log lines.", state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: "01-drop-empty-log-lines-t1dy", criteria: [], builder: null },
    { number: 2, id: "r0un", title: "Leave the running shift a note.", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: { host: "codex", model: "gpt-6.2-sol", effort: "low" } },
  ],
  receipts: [{ id: "01-drop-empty-log-lines-t1dy", itemId: "t1dy", path: ".nightshift/shifts/tidy-logs/receipts/01-drop-empty-log-lines-t1dy.md", kind: RECEIPT_KINDS.receipt }],
  evidence: [],
  snags: null,
  messages: {
    path: ".nightshift/shifts/tidy-logs/inbox/messages.md",
    messages: [
      { from: MESSAGE_SENDERS.owner, time: "2026-12-01 22:10:00 (UTC+04:00)", text: "Leave the blank lines out." },
      { from: MESSAGE_SENDERS.agent, time: "2026-12-01 22:12:00 (UTC+04:00)", text: "The tidy pass drops them." },
    ],
  },
  shiftLog: null,
  agents: [],
  checks: [], checking: null,
  review: { findings: [], first: [], recordedOrder: false },
  reviews: [],
  agentReviews: [],
  competitions: [],
  waitingChanges: [],
};

const RECEIPT = "# 1. Drop empty log lines.\n\n<!-- nightshift:nav -->\n[Index](./README.md)\n<!-- /nightshift:nav -->\n\nA blank line is no longer kept.\n\n<!-- session-data\nb22d 1 2 ticked\n-->\n";

let sent: { url: string; body: unknown }[];
let diffAnswer: unknown;

/** A patch longer than one part an agent reads at a time. */
const PATCH = "+line\n".repeat(9_000);

const json = (body: unknown, status: number = HTTP_STATUS.ok) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const start = (address = "/projects/p1/shifts/tidy-logs") => {
  const catalog = new ActionCatalog();
  const router = createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }], { initialEntries: [address] });
  renderWithProviders(<RouterProvider router={router} />, { catalog });
  return catalog;
};

describe("the shift page", () => {
  beforeEach(() => {
    sent = [];
    diffAnswer = { diff: { branch: "night", base: "main", stat: "1 file", patch: PATCH }, problem: null };
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push({ url, body });
        return json({ ok: true, output: "" });
      }
      if (url.endsWith("/receipts/01-drop-empty-log-lines-t1dy")) return json({ id: "01-drop-empty-log-lines-t1dy", itemId: "t1dy", path: ".nightshift/shifts/tidy-logs/receipts/01-drop-empty-log-lines-t1dy.md", kind: RECEIPT_KINDS.receipt, markdown: RECEIPT });
      if (url.endsWith("/shifts/tidy-logs")) return json(SHIFT);
      if (url.endsWith("/shifts/tidy-logs/diff")) return json(diffAnswer);
      if (url.endsWith("/running")) return json({ running: [] });
      return new Response(null, { status: 204 });
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows the thread, and sends a message by click without asking for approval", async () => {
    const catalog = start();
    const thread = await screen.findByTestId("shift-messages");
    expect(within(thread).getByText("Leave the blank lines out.")).toBeInTheDocument();
    expect(within(thread).getByText(/^The shift ·/)).toBeInTheDocument();
    expect(catalog.list().map((entry) => entry.key)).toEqual(expect.arrayContaining(["shift.stop", "shift.message"]));

    await userEvent.type(screen.getByPlaceholderText("What should the shift know?"), "Keep going.");
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => { expect(sent).toEqual([{ url: "/api/projects/p1/shifts/tidy-logs/messages", body: { text: "Keep going." } }]); });
    expect(screen.queryByText("Allow this change?")).toBeNull();
  });

  it.each([
    { place: SHIFT_PLACES.live, tab: "shifts" },
    { place: SHIFT_PLACES.filed, tab: "archive" },
  ])("leads from the project's name to the $tab tab for a $place shift", async ({ place, tab }) => {
    stubFetch(({ url }) => {
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url.endsWith("/shifts/tidy-logs")) return json({ ...SHIFT, place });
      return new Response(null, { status: 204 });
    });
    start();
    expect(await screen.findByRole("link", { name: "harbor" })).toHaveAttribute("href", `/projects/p1?tab=${tab}`);
  });

  it("leads on to the shifts and the archive from a link to a shift that is gone", async () => {
    stubFetch(() => json({ error: ERROR_CODES.notFound }, HTTP_STATUS.notFound));
    start("/projects/p1/shifts/long-gone");
    const gone = await screen.findByTestId("shift-gone");
    expect(gone).toHaveTextContent("long-gone");
    expect(within(gone).getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(expect.arrayContaining(["/projects/p1?tab=shifts", "/projects/p1?tab=archive"]));
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  });

  it("goes on to the project's shifts once the shift is deleted, though the page learns first that it is gone", async () => {
    let gone = false;
    let readAfter = false;
    let answer = (): void => undefined;
    stubFetch(({ url, method }) => {
      if (method === "POST" && url.endsWith("/delete")) {
        gone = true;
        return new Promise<Response>((resolve) => { answer = () => { resolve(json({ outcome: "deleted", shiftId: "tidy-logs" })); }; });
      }
      if (url.endsWith("/delete-preview")) return json({ name: "tidy-logs", title: "Tidy the logs", atWork: null, worktrees: [], branches: [], stays: [] });
      if (url.endsWith("/shifts/tidy-logs")) readAfter = gone;
      if (url.endsWith("/shifts/tidy-logs")) return gone ? json({ error: ERROR_CODES.notFound }, HTTP_STATUS.notFound) : json({ ...SHIFT, state: SHIFT_STATES.stopped, pause: { from: "2026-12-19T21:40:00Z", to: null, why: PAUSE_REASONS.owner, said: null } });
      return new Response(null, { status: 204 });
    });
    const router = createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }, { path: "/projects/:projectId", element: <p>The project</p> }], { initialEntries: ["/projects/p1/shifts/tidy-logs"] });
    const ReadAgain = () => {
      const queryClient = useQueryClient();
      return <button type="button" data-testid="read-again" onClick={() => { void queryClient.invalidateQueries(); }} />;
    };
    renderWithProviders(<><ReadAgain /><RouterProvider router={router} /></>);
    await userEvent.click(await screen.findByRole("button", { name: "Delete the shift" }));
    const dialog = within(await screen.findByRole("dialog"));
    await userEvent.type(await dialog.findByRole("textbox"), "Tidy the logs");
    await userEvent.click(dialog.getByRole("button", { name: "Delete the shift" }));
    await waitFor(() => { expect(gone).toBe(true); });
    // The server tells of the changed folder before it answers.
    fireEvent.click(screen.getByTestId("read-again"));
    await waitFor(() => { expect(readAfter).toBe(true); });
    answer();
    expect(await screen.findByText("The project")).toBeInTheDocument();
    expect(router.state.location.search).toBe("?tab=shifts");
  });

  it("leads to the project's own page when the project cannot be read, as with its drive unplugged", async () => {
    stubFetch(({ url }) => (url === "/api/projects" ? json({ listPath: "/l", projects: [{ id: "p1", name: "Harbor", path: "/drive/harbor", state: "missing" }] }) : json({ error: ERROR_CODES.notFound }, HTTP_STATUS.notFound)));
    const router = createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }, { path: "/projects/:projectId", element: <p>The project</p> }], { initialEntries: ["/projects/p1/shifts/tidy-logs"] });
    renderWithProviders(<RouterProvider router={router} />);
    expect(await screen.findByText("The project")).toBeInTheDocument();
  });

  it("keeps what is typed while a message is still on its way", async () => {
    let answer = (): void => undefined;
    stubFetch(({ url, method }) => {
      if (method === "POST") return new Promise<Response>((resolve) => { answer = () => { resolve(json({ ok: true, output: "" })); }; });
      return url.endsWith("/shifts/tidy-logs") ? json(SHIFT) : new Response(null, { status: 204 });
    });
    start();
    const box = await screen.findByRole("textbox", { name: "Message the shift" });
    await userEvent.type(box, "Keep going.");
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    await userEvent.type(box, " And test it.");
    answer();
    await waitFor(() => { expect(box).toHaveValue("And test it."); });
  });

  it("lets an agent show one part of the page, the settings of a shift that is over among them", async () => {
    stubFetch(({ url }) => (url.endsWith("/shifts/tidy-logs") ? json({ ...SHIFT, state: SHIFT_STATES.ended }) : new Response(null, { status: 204 })));
    const catalog = start();
    await screen.findByTestId("shift-page");
    await catalog.execute({ key: "shift.tab", args: { tab: "log" }, idempotencyKey: "tab-1" });
    expect(await screen.findByRole("radio", { name: "Shift log" })).toBeChecked();
    expect(catalog.describe("shift.tab")?.arguments.properties.tab).toMatchObject({ enum: expect.arrayContaining(["settings"]) as unknown });
  });

  it("adds a sent message to the thread, and a reason of only spaces stops the shift with no reason", async () => {
    const kept = [...(SHIFT.messages?.messages ?? [])];
    stubFetch(({ url, method, body }) => {
      if (method === "POST") {
        sent.push({ url, body });
        if (url.endsWith("/messages")) kept.push({ from: MESSAGE_SENDERS.owner, time: "2026-12-01 22:20:00 (UTC+04:00)", text: (body as { text: string }).text });
        return json({ ok: true, output: "" });
      }
      if (url.endsWith("/shifts/tidy-logs")) return json({ ...SHIFT, messages: { path: ".nightshift/shifts/tidy-logs/inbox/messages.md", messages: kept } });
      return new Response(null, { status: 204 });
    });
    start();
    await userEvent.type(await screen.findByRole("textbox", { name: "Message the shift" }), "Keep going.");
    await userEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(await within(screen.getByTestId("shift-messages")).findByText("Keep going.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Stop the shift" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Stop the shift Tidy the logs?" }));
    await userEvent.type(dialog.getByRole("textbox", { name: "Why (optional)" }), "   ");
    await userEvent.click(dialog.getByRole("button", { name: "Stop the shift" }));
    await waitFor(() => { expect(sent.at(-1)).toEqual({ url: "/api/projects/p1/shifts/tidy-logs/stop", body: {} }); });
  });

  it("counts the subagents no record names with the agents at work, where it says who works and what a stop ends", async () => {
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) return json({ projectId: "p1", shiftId: "tidy-logs", events: [], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] });
      if (url.endsWith("/shifts/tidy-logs")) return json({ ...SHIFT, subagents: 6 });
      return new Response(null, { status: 204 });
    });
    start();
    const now = await screen.findByTestId("agents-at-work");
    expect(now).toHaveTextContent("7 agents working now");
    expect(within(now).getAllByRole("listitem").map((role) => role.textContent)).toEqual(["1 Coordinator", "6 other subagents"]);
    await userEvent.click(screen.getByRole("button", { name: "Stop the shift" }));
    expect(await screen.findByRole("dialog", { name: "Stop the shift Tidy the logs?" })).toHaveTextContent("Stops with it: 1 Coordinator · 6 other subagents.");
  });

  it("says that a crashed agent crashed, offers no stop, and lists its own moments by its name", async () => {
    const agent: ShiftDetail = { ...SHIFT, id: "tidy-logs-builder-r0un", role: AGENT_ROLES.builder, number: 2, parentId: "tidy-logs", itemId: "r0un", gone: LEAVE_REASONS.crashed };
    const moment = (id: string, kind: TimelineEvent["kind"], minute: number, number: number): TimelineEvent => ({ id, kind, at: `2026-12-20T08:${String(minute)}:00Z`, itemId: "r0un", decisionId: null, title: null, role: AGENT_ROLES.builder, number, failed: false, left: null, said: null });
    const events = [moment("a", TIMELINE_KINDS.agentJoined, 10, 1), moment("b", TIMELINE_KINDS.agentJoined, 20, 2), moment("c", TIMELINE_KINDS.agentEnded, 30, 2)];
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) return json({ projectId: "p1", shiftId: "tidy-logs", events, decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] });
      if (url.endsWith("/shifts/tidy-logs-builder-r0un")) return json(agent);
      if (url.endsWith("/shifts/tidy-logs")) return json(SHIFT);
      return new Response(null, { status: 204 });
    });
    const catalog = start("/projects/p1/shifts/tidy-logs-builder-r0un?section=timeline");
    await waitFor(() => { expect(screen.getAllByTestId("moment-agent").map((name) => name.textContent)).toEqual(["Builder 2", "Builder 2"]); });
    expect(screen.getByText("Crashed")).toBeInTheDocument();
    expect(screen.queryByText("Working")).toBeNull();
    expect(screen.queryByRole("button", { name: "Stop this agent" })).toBeNull();
    expect(catalog.list().map((entry) => entry.key)).not.toContain("shift.stop");
  });

  it("puts a change an agent asks for to the person, and makes it only on their own click", async () => {
    let waiting: ShiftDetail["waitingChanges"] = [];
    const asked: { url: string; body: unknown; person: boolean }[] = [];
    stubFetch(({ url, method, body, headers }) => {
      if (method === "POST") {
        asked.push({ url, body, person: headers.get(PERSON_CLICK_HEADER) === "1" });
        waiting = url.endsWith("/rule") ? [{ id: "c1", question: "Change it?", at: 1, kind: WAITING_CHANGES.rule, rule: "elevation.daemons.policy", value: "allow", scope: "shift" }] : [];
        return json({ outcome: "waiting", shiftId: "tidy-logs" });
      }
      if (url.endsWith("/shifts/tidy-logs")) return json({ ...SHIFT, waitingChanges: waiting });
      if (url === fillPath(PLAN_PATHS.settings, { projectId: "p1" })) return json({ settings: [ruleSetting("elevation.daemons.policy", { kind: "choice", choices: ["allow", "deny"], value: "deny" })], first: [], ended: false });
      return new Response(null, { status: 204 });
    });
    const catalog = start();
    await screen.findByTestId("shift-messages");
    expect(screen.queryByTestId("waiting-changes")).toBeNull();

    const args = { rule: "elevation.daemons.policy", value: "allow", scope: "shift" };
    const receipt = await catalog.execute({ key: "shift.rule", args, idempotencyKey: "agent-1" });
    expect(receipt.status).toBe("executed");
    expect(asked).toEqual([{ url: "/api/projects/p1/shifts/tidy-logs/rule", body: { rule: "elevation.daemons.policy", scope: "shift", value: "allow" }, person: false }]);
    const card = await screen.findByTestId("waiting-changes");
    // The setting and its value as the settings call them.
    await waitFor(() => { expect(card).toHaveTextContent('Set "Background services" to "Yes" for this shift only'); });

    const byAgent = await catalog.execute({ key: "shift.change.answer", args: { changeId: "c1", accept: true }, idempotencyKey: "agent-2" });
    expect(byAgent.status).toBe("rejected");
    await userEvent.click(within(card).getByRole("button", { name: "Accept" }));
    await waitFor(() => { expect(asked.at(-1)).toEqual({ url: "/api/projects/p1/shifts/tidy-logs/changes/c1", body: { accept: true }, person: true }); });
    await waitFor(() => { expect(screen.queryByTestId("waiting-changes")).toBeNull(); });
  });

  it("says who works each item: who it is meant for while it waits, and the main agent on what it worked", async () => {
    const seat = { from: 1_797_728_400, to: 1_797_729_000, itemId: "t1dy", role: null, number: null, host: "claude", connection: null, model: "claude-haiku", subagent: false, character: null };
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) return json({ projectId: "p1", shiftId: "tidy-logs", events: [], decisions: { parked: 0, answered: 0 }, after: {}, seats: [seat], records: [] });
      return url.endsWith("/shifts/tidy-logs") ? json(SHIFT) : new Response(null, { status: 204 });
    });
    start();
    const [done, waiting] = await screen.findAllByTestId("shift-item");
    await waitFor(() => { expect(done).toHaveTextContent(/Haiku.*Claude/); });
    expect(waiting).toHaveTextContent(/GPT 6\.2.*Codex/);
    expect(waiting).not.toHaveTextContent("Haiku");
  });

  it("opens an item's receipt without the blocks kept for tools", async () => {
    start();
    await userEvent.click(await screen.findByText("1. Drop empty log lines."));
    await userEvent.click(await screen.findByRole("button", { name: "Receipt" }));
    expect(await screen.findByText(/A blank line is no longer kept\./)).toBeInTheDocument();
    expect(screen.queryByText(/session-data/)).toBeNull();
    expect(screen.queryByText(/nightshift:nav/)).toBeNull();
  });

  it("reaches an item by Tab and opens it with Enter", async () => {
    start();
    const card = await screen.findByRole("button", { name: /Drop empty log lines\./ });
    for (let step = 0; step < 100 && document.activeElement !== card; step += 1) await userEvent.tab();
    expect(card).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByTestId("item-view")).toBeInTheDocument();
  });

  it("says that its moments could not be read, never that there are none, and reads them again", async () => {
    let answers = false;
    const started: TimelineEvent = { id: "s", kind: TIMELINE_KINDS.start, at: "2026-12-20T08:00:00Z", itemId: null, decisionId: null, title: null, role: null, number: null, failed: false, left: null, said: null };
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) {
        return answers
          ? json({ projectId: "p1", shiftId: "tidy-logs", events: [started], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] })
          : Response.json({ error: ERROR_CODES.internal }, { status: HTTP_STATUS.internalError });
      }
      if (url.endsWith("/shifts/tidy-logs")) return json(SHIFT);
      return new Response(null, { status: 204 });
    });
    start("/projects/p1/shifts/tidy-logs?section=timeline");
    const again = await screen.findByRole("button", { name: "Try again" });
    expect(screen.queryByText("No moments recorded yet.")).toBeNull();
    answers = true;
    await userEvent.click(again);
    expect(await screen.findByText("Shift started")).toBeInTheDocument();
  });

  it("lets an agent read the whole patch a part at a time, none of it cut off", async () => {
    const catalog = start();
    await screen.findByTestId("shift-messages");
    let read = "";
    let from: number | null = 0;
    while (from !== null) {
      const receipt = await catalog.execute({ key: "shift.diff", args: { from }, idempotencyKey: `diff-${String(from)}` });
      const result = receipt.result as { patch: string; next: number | null; total: number };
      expect(result.total).toBe(PATCH.length);
      read += result.patch;
      from = result.next;
    }
    expect(read).toBe(PATCH);
  });

  it("says plainly that a shift with no branch has nothing to compare, and names the folder Git could not read", async () => {
    diffAnswer = { diff: null, problem: { kind: DIFF_PROBLEMS.noBranch, branch: null, folder: null } };
    start();
    await userEvent.click(await screen.findByRole("radio", { name: "What changed" }));
    expect(await screen.findByText("This shift did not record a branch, so there is nothing to compare.")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("holds an agent's message for the person's approval", async () => {
    const catalog = start();
    await screen.findByTestId("shift-messages");
    const receipt = await catalog.execute({ key: "shift.message", args: { text: "From an agent." }, idempotencyKey: "agent-1" });
    expect(receipt.status).toBe("awaiting-approval");
    expect(sent).toEqual([]);
  });
});

describe("a shift no agent has worked yet", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("says it has not started instead of timing the decisions parked on it, and names no agent", async () => {
    const waiting: ShiftDetail = {
      ...SHIFT,
      id: "word-tools",
      state: SHIFT_STATES.notArmed,
      ticked: 0,
      open: 2,
      models: [],
      tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 },
      time: { workingSeconds: 0, pausedSeconds: 0 },
      messages: null,
      receipts: [],
    };
    stubFetch(({ url }) => {
      if (url.endsWith("/shifts/word-tools")) return json(waiting);
      if (url.endsWith("/shifts/word-tools/timeline")) {
        return json({ projectId: "p1", shiftId: "word-tools", after: {}, seats: [], decisions: { parked: 2, answered: 2 }, events: [
          { id: "e1", kind: TIMELINE_KINDS.decisionParked, at: "2026-12-15T01:24:00+04:00", itemId: null, decisionId: "e2e1", title: null, role: null, number: null, failed: false },
          { id: "e2", kind: TIMELINE_KINDS.decisionParked, at: "2026-12-15T01:35:00+04:00", itemId: null, decisionId: "e2e2", title: null, role: null, number: null, failed: false },
        ] });
      }
      return new Response(null, { status: 204 });
    });
    const router = createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }], { initialEntries: ["/projects/p1/shifts/word-tools"] });
    renderWithProviders(<RouterProvider router={router} />);
    expect(await screen.findByText("Not started yet")).toBeInTheDocument();
    expect(screen.getByText("No agent has worked on it yet.")).toBeInTheDocument();
    expect(screen.queryByText("11 min")).toBeNull();
    expect(screen.queryByText("Model not recorded")).toBeNull();
    // With nothing parked on it there is nothing to review yet.
    expect(screen.queryByText("Morning review")).toBeNull();
  });

  it("opens every model and the sum of their tokens when more worked than the card shows", async () => {
    const work = (model: string, output: number) => ({ ran: MODEL_RUNS.own, host: "claude", connection: null, model, agents: 1, seconds: 60, tokens: { input: 1000, cacheWrite: 0, cacheRead: 2000, output, reasoning: 0 }, unsplitTokens: 0, untold: 0, untimed: 0 });
    const shift: ShiftDetail = { ...SHIFT, state: SHIFT_STATES.ended, agents: [], work: [work("claude-haiku", 1000), work("claude-opus", 3000), work("claude-sonnet", 2000)], messages: null };
    stubFetch(({ url }) => (url.endsWith("/shifts/tidy-logs") ? json(shift) : new Response(null, { status: 204 })));
    const router = createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }], { initialEntries: ["/projects/p1/shifts/tidy-logs"] });
    renderWithProviders(<RouterProvider router={router} />);
    await userEvent.click(await screen.findByRole("button", { name: "Show all 3" }));
    const dialog = await screen.findByRole("dialog", { name: "Agents" });
    expect(within(dialog).getAllByTestId("model-row")).toHaveLength(3);
    const figures = within(within(dialog).getByTestId("models-sum")).getAllByRole("cell").map((cell) => cell.textContent);
    expect(figures).toEqual(["", "3K", "0", "6K", "6K", "15K"]);
  });

  it("reads as finished once its items are all done, though no run of it is on record", async () => {
    const done: ShiftDetail = { ...SHIFT, id: "word-tools", state: SHIFT_STATES.notArmed, items: SHIFT.items.map((item) => ({ ...item, state: ITEM_STATES.ticked })), ticked: SHIFT.items.length, open: 0, stopped: 0, models: [], agents: [], time: { workingSeconds: 0, pausedSeconds: 0 }, messages: null };
    stubFetch(({ url }) => (url.endsWith("/shifts/word-tools") ? json(done) : new Response(null, { status: 204 })));
    const router = createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }], { initialEntries: ["/projects/p1/shifts/word-tools"] });
    renderWithProviders(<RouterProvider router={router} />);
    expect(await screen.findByText("Finished")).toBeInTheDocument();
    expect(screen.queryByText(/not started/i)).toBeNull();
    expect(screen.queryByText("No agent has worked on it yet.")).toBeNull();
  });
});

describe("a shift with every item done that nobody ended", () => {
  afterEach(() => vi.unstubAllGlobals());

  const done: ShiftDetail = { ...SHIFT, ticked: SHIFT.items.length, open: 0, openItemId: null, items: SHIFT.items.map((item) => ({ ...item, state: ITEM_STATES.ticked })), messages: null };

  it.each([
    ["one no session is on record for", SHIFT_STATES.notArmed],
    ["one whose session never clocked out", SHIFT_STATES.armed],
  ])("is stopped where it is archived, and then archived as a finished one: %s", async (_, state) => {
    const asked: string[] = [];
    let shift: ShiftDetail = { ...done, state };
    stubFetch(({ url, method }) => {
      if (method === "POST") {
        asked.push(url);
        shift = { ...done, state: SHIFT_STATES.stopped, leaves: { items: [], decisions: [], findings: 0 } };
        return json({ outcome: "stopped", shiftId: "tidy-logs" });
      }
      return url.endsWith("/shifts/tidy-logs") ? json(shift) : new Response(null, { status: 204 });
    });
    start();
    const panel = within(await screen.findByTestId("end-first"));
    expect(screen.queryByTestId("archive-shift")).toBeNull();
    await userEvent.click(panel.getByRole("button", { name: "Stop the shift" }));
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Stop the shift" }));
    expect(await screen.findByTestId("archive-shift")).toBeInTheDocument();
    expect(asked).toEqual(["/api/projects/p1/shifts/tidy-logs/stop"]);
    expect(screen.getByText("Finished")).toBeInTheDocument();
    // A start of a shift with nothing left to do is refused, so none is offered.
    expect(screen.queryByTestId("paused-shift")).toBeNull();
  });

  it("names the items that lack their evidence, and Resume goes on with it", async () => {
    const asked: string[] = [];
    stubFetch(({ url, method }) => {
      if (method === "POST") {
        asked.push(url);
        return json({ outcome: "started", shiftId: "tidy-logs" });
      }
      return url.endsWith("/shifts/tidy-logs") ? json({ ...done, state: SHIFT_STATES.stopped, evidenceMissing: ["1. Sort the logs."] }) : new Response(null, { status: 204 });
    });
    start();
    expect(await screen.findByTestId("evidence-missing")).toHaveTextContent("1. Sort the logs.");
    expect(screen.getByText("Finished")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Resume" }));
    await waitFor(() => { expect(asked).toEqual(["/api/projects/p1/shifts/tidy-logs/resume"]); });
  });

  it("names who is still at work on it, and is not called finished meanwhile", async () => {
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) return json({ projectId: "p1", shiftId: "tidy-logs", events: [], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] });
      return url.endsWith("/shifts/tidy-logs") ? json({ ...done, subagents: 2 }) : new Response(null, { status: 204 });
    });
    start();
    await waitFor(() => { expect(screen.getByTestId("end-first")).toHaveTextContent("1 Coordinator · 2 other subagents"); });
    expect(screen.queryByText("Finished")).toBeNull();
  });
});
