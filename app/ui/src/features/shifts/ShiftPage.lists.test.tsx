import { AGREEMENTS, REVIEW_CHOICES } from "@contracts/plans";
import type { ShiftDetail } from "@contracts/shifts";
import { AGENT_VERDICTS, ITEM_SECTIONS, ITEM_STATES, RECEIPT_KINDS, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { fireEvent, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { ShiftPage } from "./ShiftPage";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const finished: ShiftDetail = emptyShift("export-notes", {
  title: "Harbor export",
  state: SHIFT_STATES.ended,
  ticked: 1,
  items: [{ number: 1, id: "a1aa", title: "Write it for Harbor export.", state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: "01-write-it-a1aa", criteria: [], builder: null }],
  receipts: [{
    id: "01-write-it-a1aa",
    itemId: "a1aa",
    path: ".nightshift/shifts/export-notes/receipts/01-write-it-a1aa.md",
    kind: RECEIPT_KINDS.receipt,
    agent: "Coordinator · Claude Opus 5.6",
    startedAt: "2026-12-25T12:14:05Z",
    endedAt: "2026-12-25T14:19:36Z",
    workingSeconds: 145,
    tokens: { input: 126, cacheWrite: 597990, cacheRead: 17488652, output: 84548, reasoning: 22790 },
  }],
  snags: {
    path: ".nightshift/shifts/export-notes/inbox/snag-log.md",
    entries: [{ id: "ab12", itemId: null, text: "The lamp flickers · seen twice · fixed in abc1234 · 2026-12-10", title: "The lamp flickers", evidence: "seen twice", disposition: "fixed in abc1234", day: "2026-12-10", path: ".nightshift/shifts/night/inbox/snags/the-lamp-flickers-ab12.md" }],
    filed: null,
  },
});

const archived: ShiftDetail = { ...finished, id: "2026-11-18~export-notes", place: SHIFT_PLACES.filed, archive: "2026-11-18" };

const atWork: ShiftDetail = emptyShift("tidy-logs", {
  title: "Harbor tidy",
  state: SHIFT_STATES.armed,
  open: 1,
  items: [{ number: 1, id: "r0un", title: "Leave the running shift a note.", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: "01-leave-a-note-r0un", criteria: [], builder: null }],
  receipts: [{
    id: "01-leave-a-note-r0un",
    itemId: "r0un",
    path: ".nightshift/shifts/tidy-logs/receipts/01-leave-a-note-r0un.md",
    kind: RECEIPT_KINDS.receipt,
    agent: "Coordinator",
    startedAt: "2026-12-26T08:00:00Z",
    workingSeconds: 90,
  }],
});

const bare: ShiftDetail = emptyShift("bare", {
  title: "Bare",
  items: [{ number: 1, id: "b1bb", title: "Write it.", state: ITEM_STATES.ticked, closing: null, ownerMarked: false, receiptId: "01-write-it-b1bb", criteria: [], builder: null }],
  receipts: [{ id: "01-write-it-b1bb", itemId: "b1bb", path: ".nightshift/shifts/bare/receipts/01-write-it-b1bb.md", kind: RECEIPT_KINDS.receipt }],
});

const [one] = finished.items;
const together: ShiftDetail = {
  ...finished,
  id: "together",
  ticked: 2,
  items: one === undefined ? [] : [one, { ...one, number: 2, id: "c2cc", title: "Name its file.", receiptId: "02-name-its-file-c2cc" }],
  receipts: [
    ...finished.receipts,
    { id: "02-name-its-file-c2cc", itemId: "c2cc", path: ".nightshift/shifts/together/receipts/02-name-its-file-c2cc.md", kind: RECEIPT_KINDS.receipt, countedWith: "1. Write it for Harbor export." },
  ],
};

/** An item whose first stretch goes on: its receipt has no figure yet. */
const begun: ShiftDetail = {
  ...atWork,
  id: "begun",
  receipts: [{ id: "01-leave-a-note-r0un", itemId: "r0un", path: ".nightshift/shifts/begun/receipts/01-leave-a-note-r0un.md", kind: RECEIPT_KINDS.receipt }],
};

/** An item with a little time of its own, while most of its work is counted with another. */
const partly: ShiftDetail = {
  ...together,
  id: "partly",
  receipts: together.receipts.map((receipt) => (receipt.countedWith === undefined ? receipt : { ...receipt, workingSeconds: 1 })),
};

/** A shift whose list says what each item asks for, one of them not started. */
const asked: ShiftDetail = {
  ...finished,
  id: "asked",
  open: 1,
  planned: {
    coordinator: null,
    builders: null,
    roles: { builder: null, review: [{ host: "codex" }], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [] },
    items: [
      { id: one?.id ?? null, builder: { host: "cursor", model: "grok" }, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [{ host: "claude" }, { host: "codex" }], competition: null },
      { id: "d3dd", builder: null, review: REVIEW_CHOICES.none, reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [], competition: { count: 3, pace: "together", groupSize: null, paceWords: "all at once", candidates: [{ host: "claude" }, { host: "cursor" }, { host: "claude" }], judge: { person: true, coordinator: false, agents: [{ host: "codex" }] }, strategy: "majority", unworkable: null } },
    ],
  },
  items: one === undefined ? [] : [
    {
      ...one,
      criteria: ["The heading stays.", "Old files open."],
      sections: [
        { part: ITEM_SECTIONS.what, name: null, text: "- Keep the heading." },
        { part: ITEM_SECTIONS.own, name: "Risk", text: "An old reader looks for it." },
        { part: ITEM_SECTIONS.verify, name: null, text: "`npm test`" },
      ],
    },
    { number: 2, id: "d3dd", title: "Name its file.", state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], sections: [{ part: ITEM_SECTIONS.what, name: null, text: "- Use the shift's name." }], builder: null },
  ],
  agentReviews: one === undefined ? [] : [
    { itemId: one.id, number: 1, path: ".nightshift/shifts/asked/receipts/one/reviews/review-1.md", reviewer: "codex", round: 1, turn: 1, verdict: AGENT_VERDICTS.changesRequested, at: "2026-12-25 12:10", unread: [], findings: [
      { number: 1, serious: true, text: "An old file loses its heading", settled: true, fixedIn: 2, setAside: null },
      { number: 2, serious: false, text: "The name is long", settled: true, fixedIn: null, setAside: "the export needs it" },
    ] },
    { itemId: one.id, number: 2, path: ".nightshift/shifts/asked/receipts/one/reviews/review-2.md", reviewer: "codex", round: 2, turn: 1, verdict: AGENT_VERDICTS.approved, at: "2026-12-25 12:20", unread: [], findings: [] },
  ],
};

/** The same item, read by three Reviewers who vote: one round against it, and one still going on. */
const voted: ShiftDetail = {
  ...asked,
  id: "voted",
  agentReviews: asked.agentReviews.flatMap((review) => [1, 2].map((turn) => ({ ...review, number: (review.round - 1) * 2 + turn, turn }))),
  reviewRounds: asked.agentReviews.slice(0, 1).map(({ itemId }) => ({ itemId, reviewers: 3, agreement: AGREEMENTS.majority, limits: { soft: 2, hard: 3 }, rounds: [
    { number: 1, approved: [3], returned: [1, 2], missing: [], passed: false },
    { number: 2, approved: [1, 2], returned: [], missing: [3], passed: null },
  ] })),
};

const shifts: Readonly<Record<string, ShiftDetail>> = {
  voted,
  asked,
  "export-notes": finished,
  "2026-11-18~export-notes": archived,
  "tidy-logs": atWork,
  bare,
  together,
  begun,
  partly,
};

const start = (path: string) => {
  const router = createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }], { initialEntries: [path] });
  renderWithProviders(<RouterProvider router={router} />);
  return router;
};

describe("a shift's lists as cards and as a table", () => {
  beforeEach(() => {
    stubFetch(({ url }) => {
      if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      const named = decodeURIComponent(/\/shifts\/([^/?]+)/.exec(url)?.[1] ?? "");
      const shift = shifts[named];
      if (shift === undefined) return json({ error: "not-found" }, 404);
      if (url.endsWith(`/shifts/${encodeURIComponent(named)}`) || url.endsWith(`/shifts/${named}`)) return json(shift);
      if (url.endsWith("/timeline")) return json({ projectId: "p1", shiftId: shift.id, events: [{ id: "e1", kind: TIMELINE_KINDS.start, at: "2026-12-25T12:00:00Z", itemId: null, decisionId: null, title: null, role: null, number: null, failed: false, left: null, said: null }, ...(shift.id === "begun" ? [{ id: "e2", kind: TIMELINE_KINDS.itemStarted, at: "2026-12-25T12:05:00Z", itemId: "r0un", decisionId: null, title: null, role: null, number: null, failed: false, left: null, said: null }] : [])], decisions: { parked: 0, answered: 0 }, after: {}, seats: [] });
      if (url.endsWith("/decisions")) return json({ decisions: [] });
      if (url.includes("/receipts/")) {
        const id = url.slice(url.lastIndexOf("/") + 1);
        const receipt = shift.receipts.find((one) => one.id === id);
        return receipt === undefined ? json({ error: "not-found" }, 404) : json({ ...receipt, markdown: `# ${receipt.id}\n\n## Done criteria\n\n1. Met: the export was opened and read.\n\n## What was delivered\n\nWritten.\n` });
      }
      return new Response(null, { status: 204 });
    });
  });

  afterEach(() => {
    localStorage.clear();
    vi.unstubAllGlobals();
  });

  it.each([
    ["a finished shift", "/projects/p1/shifts/export-notes"],
    ["an archived shift", `/projects/p1/shifts/${encodeURIComponent("2026-11-18~export-notes")}`],
  ])("shows the same receipt figures as cards and as a table on %s", async (_, path) => {
    start(`${path}?section=receipts`);
    const page = await screen.findByTestId("shift-page");
    const card = await within(page).findByTestId("receipt-row");
    expect(card).toHaveTextContent("1. Write it for Harbor export.");
    expect(card).toHaveTextContent("Done");
    expect(card).toHaveTextContent("Coordinator · Claude Opus 5.6");
    expect(card).toHaveTextContent("Started");
    expect(card).toHaveTextContent("Ended");
    expect(card).not.toHaveTextContent("not recorded");
    await userEvent.click(within(page).getByRole("radio", { name: "Table" }));
    const table = await within(page).findByRole("table");
    expect(table).toHaveTextContent("Item");
    expect(table).toHaveTextContent("State");
    expect(table).toHaveTextContent("Agent");
    expect(table).toHaveTextContent("Started");
    expect(table).toHaveTextContent("Ended");
    expect(table).toHaveTextContent("Time");
    expect(table).toHaveTextContent("Usage");
    expect(table).toHaveTextContent("1. Write it for Harbor export.");
    expect(table).toHaveTextContent("Coordinator · Claude Opus 5.6");
  });

  it("shows on an item who worked it, when, for how long and its tokens, as a card and as a table row", async () => {
    start("/projects/p1/shifts/export-notes");
    const page = await screen.findByTestId("shift-page");
    const card = await within(page).findByTestId("shift-item");
    const facts = ["Coordinator · Claude Opus 5.6", "Dec 25, 2026", "2 min", "18.2M tokens"];
    for (const fact of facts) expect(card).toHaveTextContent(fact);
    // From when to when, the day said once.
    expect(card).toHaveTextContent(/\d:\d\d.*–.*\d:\d\d/);
    await userEvent.click(within(page).getByRole("radio", { name: "Table" }));
    const table = await within(page).findByRole("table");
    for (const fact of facts) expect(table).toHaveTextContent(fact);
  });

  it("shows the planned candidates on an item nobody has started", async () => {
    start("/projects/p1/shifts/asked");
    const page = await screen.findByTestId("shift-page");
    const waiting = (await within(page).findAllByTestId("shift-item")).find((card) => card.textContent.includes("Name its file."));
    expect(waiting).toHaveTextContent("2 × Claude");
    expect(waiting).toHaveTextContent("Cursor");
    expect(waiting).not.toHaveTextContent("Coordinator");
  });

  it("opens what each Reviewer found of an item, and what became of it", async () => {
    start("/projects/p1/shifts/asked");
    const page = await screen.findByTestId("shift-page");
    await userEvent.click(await within(page).findByRole("button", { name: /^1\. Write it for Harbor export/ }));
    const reader = await screen.findByRole("dialog");
    await userEvent.click(within(reader).getByRole("button", { name: /^Review/ }));
    const [second, first] = within(reader).getAllByRole("region", { name: /^Review \d/ });
    expect(second).toHaveTextContent("Approved");
    expect(first).toHaveTextContent("Changes requested");
    const [serious, minor] = within(first ?? reader).getAllByTestId("reviewer-finding");
    expect(serious).toHaveTextContent("An old file loses its heading");
    expect(serious).toHaveTextContent("Fixed, as review 2 read it");
    expect(minor).toHaveTextContent("the export needs it");
  });

  it("shows the vote of several Reviewers, round by round, with who said what", async () => {
    start("/projects/p1/shifts/voted");
    const page = await screen.findByTestId("shift-page");
    await userEvent.click(await within(page).findByRole("button", { name: /^1\. Write it for Harbor export/ }));
    const reader = await screen.findByRole("dialog");
    await userEvent.click(within(reader).getByRole("button", { name: /^Review/ }));
    const [now, before] = within(reader).getAllByTestId("review-round");
    expect(now).toHaveTextContent("No verdict yet: Reviewer 3");
    expect(before).toHaveTextContent("Not passed: 1 of 3 approve");
    expect(before).toHaveTextContent("Changes requested: Reviewer 1, Reviewer 2");
    expect(within(reader).getAllByRole("region", { name: "Reviewer 2" })).toHaveLength(2);
  });

  it("leaves an item closed while its words are being copied, and opens it on a press anywhere else on the card", async () => {
    start("/projects/p1/shifts/export-notes");
    const tokens = await within(await screen.findByTestId("shift-item")).findByText(/18\.2M tokens/);
    getSelection()?.selectAllChildren(tokens);
    fireEvent.click(tokens);
    expect(screen.queryByTestId("item-view")).toBeNull();
    getSelection()?.removeAllRanges();
    fireEvent.click(tokens);
    expect(await screen.findByTestId("item-view")).toBeInTheDocument();
  });

  it("opens an item as its list asks for it, each section under its own name, and goes on to its receipt and back", async () => {
    start("/projects/p1/shifts/asked");
    await userEvent.click(await screen.findByRole("button", { name: "1. Write it for Harbor export." }));
    const item = await screen.findByTestId("item-view");
    for (const fact of ["Done", "Dec 25, 2026", "2 min", "18.2M tokens"]) expect(item).toHaveTextContent(fact);
    const parts = within(within(item).getByRole("navigation", { name: "Parts of the plan" }));
    expect(within(item).getByRole("region", { name: "What to build" })).toHaveTextContent("Keep the heading.");
    expect(within(item).queryByRole("region", { name: "Risk" })).toBeNull();
    await userEvent.click(parts.getByRole("button", { name: "Risk" }));
    expect(within(item).getByRole("region", { name: "Risk" })).toHaveTextContent("An old reader looks for it.");
    expect(within(item).queryByRole("region", { name: "What to build" })).toBeNull();
    await userEvent.click(parts.getByRole("button", { name: "How it is checked" }));
    expect(within(item).getByRole("region", { name: "How it is checked" })).toHaveTextContent("npm test");
    await userEvent.click(parts.getByRole("button", { name: "Done when" }));
    // The receipt answers the first of the two and says nothing of the other.
    await waitFor(() => { expect(within(item).getAllByTestId("receipt-criterion").map((line) => line.dataset.answer)).toEqual(["met", "not-checked"]); });

    await userEvent.click(screen.getByRole("button", { name: "Receipt" }));
    expect(await screen.findByTestId("receipt-view")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Plan" }));
    expect(await screen.findByTestId("item-view")).toHaveTextContent("Keep the heading.");
  });

  it("shows who the plan has build, take over, judge and review an item, and which line is the shift's own", async () => {
    start("/projects/p1/shifts/asked");
    const roles = async () => (await within(await screen.findByTestId("item-view")).findAllByTestId("planned-role")).map((role) => role.parentElement?.parentElement?.textContent);
    await userEvent.click(await screen.findByRole("button", { name: "1. Write it for Harbor export." }));
    expect(await roles()).toEqual(["Buildercursor · grok", "Stand-insclaudecodex", "ReviewercodexFor every item of the shift"]);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "2. Name its file." }));
    expect(await roles()).toEqual(["Candidatesclaudecursorclaude3, all at once", "JudgescodexYouMajority vote", "ReviewerNo review"]);
  });

  it("says that an item has not started, and still opens what it asks for", async () => {
    start("/projects/p1/shifts/asked");
    const [, waiting] = await screen.findAllByTestId("shift-item");
    expect(waiting).toHaveTextContent("Not started");
    await userEvent.click(screen.getByRole("button", { name: "2. Name its file." }));
    const item = await screen.findByTestId("item-view");
    expect(item).toHaveTextContent("Not started");
    expect(item).toHaveTextContent("Use the shift's name.");
    await userEvent.click(screen.getByRole("button", { name: "Receipt" }));
    expect(screen.getByText("This item has no receipt yet.")).toBeInTheDocument();
  });

  it("gives an item still at work its start and no end", async () => {
    start("/projects/p1/shifts/tidy-logs");
    const card = await screen.findByTestId("shift-item");
    expect(card).toHaveTextContent("Started");
    expect(card).not.toHaveTextContent("Ended");
    expect(card).not.toHaveTextContent("tokens");
  });

  it("shows a receipt still at work with its start and no end, and the time so far", async () => {
    start("/projects/p1/shifts/tidy-logs?section=receipts");
    const card = await screen.findByTestId("receipt-row");
    expect(card).toHaveTextContent("Started");
    expect(card).toHaveTextContent("so far");
    expect(card).not.toHaveTextContent("Ended");
    expect(card).toHaveTextContent("not recorded");
  });

  it("says since when an item is worked while its receipt has no figure yet", async () => {
    start("/projects/p1/shifts/begun?section=receipts");
    const card = await screen.findByTestId("receipt-row");
    await waitFor(() => { expect(card).toHaveTextContent("Started"); });
    expect(card).not.toHaveTextContent("Ended");
  });

  it("shows an item's own time beside the item the rest is counted with", async () => {
    start("/projects/p1/shifts/partly");
    const [, card] = await screen.findAllByTestId("shift-item");
    expect(card).toHaveTextContent("1 sec · the rest counted with “1. Write it for Harbor export.”");
  });

  it("says a figure that was not recorded, and never shows it as 0", async () => {
    start("/projects/p1/shifts/bare?section=receipts");
    const card = await screen.findByTestId("receipt-row");
    expect(card).toHaveTextContent("not recorded");
    expect(card).not.toHaveTextContent("0 tokens");
    expect(card.textContent).not.toMatch(/\b0\b/);
  });

  it("gives an item the time its receipt records, and names the item another is counted with", async () => {
    start("/projects/p1/shifts/together");
    const [own, other] = await screen.findAllByTestId("shift-item");
    // 145 seconds, as the receipt says, whatever lies between its start and its end.
    expect(own).toHaveTextContent("2 min");
    expect(other).toHaveTextContent("counted with “1. Write it for Harbor export.”");
    cleanup();
    start("/projects/p1/shifts/together?section=receipts");
    const [, card] = await screen.findAllByTestId("receipt-row");
    expect(card).toHaveTextContent("counted with “1. Write it for Harbor export.”");
    expect(card).not.toHaveTextContent("0 tokens");
  });

  it("shows each finding as a card with its evidence, how it was settled and its date, and as a table of the same", async () => {
    start("/projects/p1/shifts/export-notes?section=findings");
    const page = await screen.findByTestId("shift-page");
    const card = await within(page).findByTestId("finding-card");
    expect(card).toHaveTextContent("The lamp flickers");
    expect(card).toHaveTextContent("seen twice");
    expect(card).toHaveTextContent("fixed in abc1234");
    expect(card).toHaveTextContent("2026");
    await userEvent.click(within(page).getByRole("radio", { name: "Table" }));
    const table = await within(page).findByRole("table");
    expect(table).toHaveTextContent("Name");
    expect(table).toHaveTextContent("Created");
    expect(table).toHaveTextContent("The lamp flickers");
    expect(table).toHaveTextContent("fixed in abc1234");
  });

  it("keeps the cards and table choice after a reload and on another shift, and shows the switch only on the four lists", async () => {
    start("/projects/p1/shifts/export-notes?section=receipts");
    const page = await screen.findByTestId("shift-page");
    expect(within(page).getByRole("radio", { name: "Cards" })).toBeChecked();
    await userEvent.click(within(page).getByRole("radio", { name: "Table" }));
    expect(await within(page).findByRole("table")).toBeInTheDocument();

    await userEvent.click(within(page).getByRole("radio", { name: "Shift log" }));
    await waitFor(() => { expect(within(page).queryByRole("radio", { name: "Table" })).toBeNull(); });

    cleanup();
    start("/projects/p1/shifts/bare?section=receipts");
    expect(await screen.findByRole("table")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Table" })).toBeChecked();
  });

  it("switches items between cards and a table, and keeps the switch off the shift log", async () => {
    start("/projects/p1/shifts/export-notes");
    const page = await screen.findByTestId("shift-page");
    expect(await within(page).findByTestId("shift-item")).toHaveTextContent("Write it for Harbor export.");
    expect(within(page).getByRole("radio", { name: "Cards" })).toBeInTheDocument();
    await userEvent.click(within(page).getByRole("radio", { name: "Table" }));
    expect(await within(page).findByRole("table")).toHaveTextContent("Write it for Harbor export.");
    await userEvent.click(within(page).getByRole("radio", { name: "Receipts" }));
    expect(within(page).getByRole("radio", { name: "Table" })).toBeInTheDocument();
    await userEvent.click(within(page).getByRole("radio", { name: "Shift log" }));
    await waitFor(() => { expect(within(page).queryByRole("radio", { name: "Table" })).toBeNull(); });
  });

  it("opens a receipt from its table row, as its card does", async () => {
    start("/projects/p1/shifts/export-notes?section=receipts");
    await userEvent.click(await screen.findByRole("radio", { name: "Table" }));
    const table = await screen.findByRole("table");
    await userEvent.click(within(table).getByText("1. Write it for Harbor export."));
    expect(await screen.findByTestId("record-full")).toBeInTheDocument();
  });
});
