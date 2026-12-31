import { type Decision, DECISION_STATES } from "@contracts/plans";
import { FINDING_KINDS, ITEM_STATES, SHIFT_PLACES, SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import { TIMELINE_KINDS, type TimelineEvent } from "@contracts/timeline";
import { DecisionActions } from "@features/decisions/DecisionActions";
import { DecisionsPage } from "@features/decisions/DecisionsPage";
import { ShiftPage } from "@features/shifts/ShiftPage";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../test/fetch-stub";
import { renderWithProviders } from "../../test/render";
import { emptyShift } from "../../test/shift";

const PARKED = "2026-11-18 07:05 (UTC+04:00)";
const decisionOf = (id: string, title: string, over: Partial<Decision> = {}): Decision => ({
  id, title, kind: "decision", status: "open", state: DECISION_STATES.open, shift: "export-notes", item: "b2bb", by: "", computer: "", created: PARKED, answered: "", answeredAt: "", answer: "",
  archived: false, notice: false, text: "Keep it? · Default: keep the heading.", path: `shifts/export-notes/inbox/decisions/${id}.md`, receipt: null, ask: null, itemTitle: "2. Check the export.", followUp: false, priority: "high", tags: ["docs"], ...over,
});
const APPROVED = { status: "approved", state: DECISION_STATES.approved, by: "Mina", answeredAt: PARKED } as const;

const event = (id: string, kind: TimelineEvent["kind"], decisionId: string, title: string): TimelineEvent =>
  ({ id, kind, at: "2026-11-18T07:05:00+04:00", itemId: "b2bb", decisionId, title, role: null, number: null, failed: false, left: null, said: null });

/** The project's records: a question still open, one answered before, one of another shift, and one the timeline names whose file is gone. */
let records: Decision[];
let refuse: boolean;

const shiftNow = (id: string): ShiftDetail =>
  emptyShift(id, {
    title: "Export the notes",
    place: id.includes("~") ? SHIFT_PLACES.filed : SHIFT_PLACES.live,
    state: id.includes("~") ? SHIFT_STATES.ended : SHIFT_STATES.armed,
    items: [{ number: 2, id: "b2bb", title: "Check the export.", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null }],
    review: {
      findings: records.filter((one) => one.shift === "export-notes" && one.state === DECISION_STATES.open).map((one) => ({ kind: FINDING_KINDS.needsDecision, itemId: "b2bb", receiptId: null, decisionId: one.id, title: one.title, note: null })),
      first: [], recordedOrder: false,
    },
  });

const open = (path: string) => {
  const router = createMemoryRouter(
    [{ path: "/projects/:projectId/shifts/:shiftId", element: <><DecisionActions beside={() => undefined} /><ShiftPage /></> }, { path: "/decisions", element: <DecisionsPage /> }],
    { initialEntries: [path] },
  );
  renderWithProviders(<RouterProvider router={router} />);
  return router;
};

const cardOf = async (title: string): Promise<HTMLElement> => {
  const card = (await screen.findAllByTestId("decision-card")).find((one) => one.textContent.includes(title));
  if (card === undefined) throw new Error(`${title} has no card`);
  return card;
};
const waitingCount = (): string | null | undefined =>
  // A summary with nothing left to review is gone, and counts no decision.
  screen.queryAllByTestId("review-group").find((tile) => tile.getAttribute("data-kind") === FINDING_KINDS.needsDecision)?.querySelector('[data-part="count"]')?.textContent ?? "0";

describe("a shift's decisions", () => {
  beforeEach(() => {
    records = [decisionOf("k7qm", "Keep the column name"), decisionOf("a1pp", "Ship the export", APPROVED), decisionOf("z9zz", "Another shift's question", { shift: "tidy-logs" })];
    refuse = false;
    stubFetch(({ url, method }) => {
      if (method === "POST") {
        if (refuse) return Response.json({ error: "ns-refused", detail: "No Git user name." }, { status: 409 });
        const id = /decisions\/([^/]+)/.exec(url)?.[1];
        records = records.map((one) => (one.id === id ? { ...one, ...APPROVED } : one));
        return Response.json({ decision: records.find((one) => one.id === id) });
      }
      if (url === "/api/projects") return Response.json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url.endsWith("/labels")) return Response.json({ priorities: [{ key: "high", name: "High", when: "", color: "red", hidden: false }], tags: [{ key: "docs", name: "Docs", when: "", color: "blue", hidden: false }] });
      if (url.includes("/decisions")) {
        const state = new URL(url, "http://app.test").searchParams.get("state");
        return Response.json({ decisions: records.filter((one) => state === null || state === one.state) });
      }
      if (url.endsWith("/timeline")) {
        return Response.json({ projectId: "p1", shiftId: "export-notes", decisions: { parked: 3, answered: 1 }, after: {}, seats: [], events: [
          event("e1", TIMELINE_KINDS.decisionParked, "k7qm", "Keep the column name"),
          event("e2", TIMELINE_KINDS.decisionParked, "a1pp", "Ship the export"),
          event("e3", TIMELINE_KINDS.decisionParked, "g0ne", "Which folder?"),
          event("e4", TIMELINE_KINDS.decisionAnswered, "a1pp", "Ship the export"),
        ] });
      }
      if (url.includes("/images/")) return new Response(null, { status: 404 });
      const shift = /\/shifts\/([^/]+)$/.exec(url)?.[1];
      return shift === undefined ? Response.json({}) : Response.json(shiftNow(decodeURIComponent(shift)));
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it.each(["export-notes", "2026-11-18~export-notes"])("shows every decision of %s on its card, says which record is missing, and leaves other shifts' out", async (shift) => {
    open(`/projects/p1/shifts/${encodeURIComponent(shift)}?section=decisions`);
    const card = await cardOf("Keep the column name");
    expect(card).toHaveAttribute("data-state", DECISION_STATES.open);
    expect(card).toHaveTextContent("2. Check the export.");
    expect(within(card).getByTestId("decision-default")).toHaveTextContent("keep the heading.");
    expect(await within(card).findByText("High")).toBeInTheDocument();
    expect(within(card).getByText("Docs")).toBeInTheDocument();
    expect(screen.getAllByTestId("decision-card")).toHaveLength(2);
    const missing = screen.getByTestId("decision-missing");
    expect(missing).toHaveTextContent("Which folder?");
    expect(within(missing).queryByRole("button")).toBeNull();
  });

  it("answers a decision opened from the tab with the keyboard, and the card, the summary and the Decisions page change with it", async () => {
    const router = open("/projects/p1/shifts/export-notes?section=decisions");
    const card = await cardOf("Keep the column name");
    await waitFor(() => { expect(waitingCount()).toBe("1"); });
    within(card).getByRole("button", { name: "Keep the column name" }).focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.click(within(await screen.findByTestId("decision-view")).getByRole("button", { name: "Approve" }));
    await waitFor(() => { expect(screen.queryByTestId("decision-view")).toBeNull(); });
    expect(await cardOf("Keep the column name")).toHaveAttribute("data-state", DECISION_STATES.approved);
    await waitFor(() => { expect(waitingCount()).toBe("0"); });
    await router.navigate("/decisions");
    expect(await screen.findByText("Another shift's question")).toBeInTheDocument();
    expect(screen.queryByText("Keep the column name")).toBeNull();
  });

  it("keeps a refused answer's decision open and says why", async () => {
    refuse = true;
    open("/projects/p1/shifts/export-notes?section=decisions");
    await userEvent.click(within(await cardOf("Keep the column name")).getByRole("button", { name: "Approve" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("No Git user name.");
    expect(await cardOf("Keep the column name")).toHaveAttribute("data-state", DECISION_STATES.open);
    expect(waitingCount()).toBe("1");
  });

  it("opens an answered decision from its moment on the timeline, and from it the item it came up in, and opens nothing for a missing one", async () => {
    open("/projects/p1/shifts/export-notes?section=timeline");
    const [parked] = await screen.findAllByRole("button", { name: "Ship the export" });
    if (parked === undefined) throw new Error("the decision's moment opens nothing");
    await userEvent.click(parked);
    const decision = await screen.findByTestId("decision-view");
    expect(decision).toHaveTextContent("Ship the export");
    expect(decision).toHaveTextContent("Mina");
    await userEvent.click(within(decision).getByRole("button", { name: "Open the item" }));
    expect(await screen.findByTestId("item-window")).toBeInTheDocument();
    expect(screen.queryByTestId("decision-view")).toBeNull();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("item-window")).toBeNull(); });
    expect(screen.getByTestId("moment-missing")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Which folder?" })).toBeNull();
  });

  it("answers the last decision of the summary's list in place, and leaves the focus on the list it came from", async () => {
    open("/projects/p1/shifts/export-notes");
    await waitFor(() => { expect(waitingCount()).toBe("1"); });
    const tile = screen.getAllByTestId("review-group").find((one) => one.getAttribute("data-kind") === FINDING_KINDS.needsDecision);
    if (tile === undefined) throw new Error("the tile is missing");
    await userEvent.click(tile);
    const list = await screen.findByRole("dialog");
    await userEvent.click(await within(list).findByRole("button", { name: "Keep the column name" }));
    await userEvent.click(within(await screen.findByTestId("decision-view")).getByRole("button", { name: "Approve" }));
    await waitFor(() => { expect(screen.queryByTestId("decision-view")).toBeNull(); });
    expect(list).toBeInTheDocument();
    expect(within(list).queryByTestId("decision-card")).toBeNull();
    await waitFor(() => { expect(list.contains(document.activeElement)).toBe(true); });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(tile).toHaveFocus(); });
  });
});
