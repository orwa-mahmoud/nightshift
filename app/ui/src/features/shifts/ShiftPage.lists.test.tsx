import type { ShiftDetail } from "@contracts/shifts";
import { ITEM_STATES, RECEIPT_KINDS, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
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
  items: [{ number: 1, id: "a1aa", title: "Write it for Harbor export.", state: ITEM_STATES.ticked, closing: null, receiptId: "01-write-it-a1aa", criteria: [], builder: null }],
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
    entries: [{ text: "The lamp flickers · seen twice · fixed in abc1234 · 2026-12-10", title: "The lamp flickers", evidence: "seen twice", disposition: "fixed in abc1234", day: "2026-12-10" }],
    filed: null,
  },
});

const archived: ShiftDetail = { ...finished, id: "2026-11-18~export-notes", place: SHIFT_PLACES.filed, archive: "2026-11-18" };

const atWork: ShiftDetail = emptyShift("tidy-logs", {
  title: "Harbor tidy",
  state: SHIFT_STATES.armed,
  open: 1,
  items: [{ number: 1, id: "r0un", title: "Leave the running shift a note.", state: ITEM_STATES.open, closing: null, receiptId: "01-leave-a-note-r0un", criteria: [], builder: null }],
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
  items: [{ number: 1, id: "b1bb", title: "Write it.", state: ITEM_STATES.ticked, closing: null, receiptId: "01-write-it-b1bb", criteria: [], builder: null }],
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

const shifts: Readonly<Record<string, ShiftDetail>> = {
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
        return receipt === undefined ? json({ error: "not-found" }, 404) : json({ ...receipt, markdown: `# ${receipt.id}\n\nWritten.\n` });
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
    const card = await within(page).findByTestId("snag-card");
    expect(card).toHaveTextContent("The lamp flickers");
    expect(card).toHaveTextContent("seen twice");
    expect(card).toHaveTextContent("fixed in abc1234");
    expect(card).toHaveTextContent("2026");
    await userEvent.click(within(page).getByRole("radio", { name: "Table" }));
    const table = await within(page).findByRole("table");
    expect(table).toHaveTextContent("Finding");
    expect(table).toHaveTextContent("Evidence");
    expect(table).toHaveTextContent("Settled");
    expect(table).toHaveTextContent("Date");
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
    await userEvent.click(within(page).getByRole("radio", { name: "Decisions" }));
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
