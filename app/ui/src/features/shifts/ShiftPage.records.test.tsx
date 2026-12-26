import type { DecisionsResponse } from "@contracts/plans";
import { DECISION_STATES } from "@contracts/plans";
import type { ReceiptLink, ShiftDetail } from "@contracts/shifts";
import { CARRIED_KINDS, CHECK_RESULTS, EVIDENCE_KINDS, FINDING_KINDS, ITEM_STATES, RECEIPT_KINDS, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { stubFetch } from "../../../test/fetch-stub";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { ShiftPage } from "./ShiftPage";

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });

const receiptsOf = (folder: string, ids: readonly (readonly [string, string | null])[]): ReceiptLink[] =>
  ids.map(([id, itemId]) => ({ id, itemId, path: `${folder}/receipts/${id}.md`, kind: id.startsWith("morning-") ? RECEIPT_KINDS.morning : RECEIPT_KINDS.receipt }));

/** One shift of the six: three items, the second with a failed check and an open decision, the third still without a receipt. */
const shiftOf = (projectId: string, id: string, title: string, over: Partial<ShiftDetail> = {}): ShiftDetail => {
  const folder = `.nightshift/${id.includes("~") ? `archive/${id.replace("~", "/shifts/")}` : `shifts/${id}`}`;
  const filed = id.includes("~");
  return emptyShift(id, {
    title,
    place: filed ? SHIFT_PLACES.filed : SHIFT_PLACES.live,
    archive: filed ? (id.split("~")[0] ?? null) : null,
    state: SHIFT_STATES.ended,
    ticked: 2,
    stopped: 1,
    closed: 0,
    items: [
      { number: 1, id: "a1aa", title: `Write it for ${title}.`, state: ITEM_STATES.ticked, closing: null, receiptId: "01-write-it-a1aa", criteria: [], builder: null },
      { number: 2, id: "b2bb", title: `Check it for ${title}.`, state: ITEM_STATES.ticked, closing: null, receiptId: "02-check-it-b2bb", criteria: [], builder: null },
      { number: 3, id: "c3cc", title: `Ship it for ${title}.`, state: ITEM_STATES.stopped, closing: null, receiptId: null, criteria: [], builder: null },
    ],
    receipts: receiptsOf(folder, [["morning-2026-11-18-a11ce001", null], ["02-check-it-b2bb", "b2bb"], ["01-write-it-a1aa", "a1aa"]]),
    snags: { path: `${folder}/inbox/snag-log.md`, entries: [{ text: "A blank line was counted as an entry · fixed in the tidy pass", title: "A blank line was counted as an entry", evidence: "", disposition: "fixed in the tidy pass", day: "" }, { text: "The export **skipped** hidden files, see [the receipt](../receipts/01-export.md)", title: "The export **skipped** hidden files", evidence: "see [the receipt](../receipts/01-export.md)", disposition: null, day: "" }], filed: null },
    shiftLog: {
      path: `${folder}/run/shift-log.md`,
      lines: ["# Shift log", "", "- 2026-11-18 06:00 (UTC+04:00) · shift started · run export-notes · 2 items", "2026-11-18 07:10 (UTC+04:00) · watchman: the session stopped on a usage limit", "2026-11-18 08:20 (UTC+04:00) · shift ended · 2 of 2 ticked"],
    },
    checks: [
      { command: "npm test", itemId: null, result: CHECK_RESULTS.passed, attempts: [{ at: 1794960000, result: CHECK_RESULTS.passed, exit: 0, reason: "gate baseline before the shift" }] },
      { command: "npm run lint", itemId: "a1aa", result: CHECK_RESULTS.passed, attempts: [{ at: 1794970000, result: CHECK_RESULTS.passed, exit: 0, reason: "item gate" }] },
      { command: "npm test", itemId: "a1aa", result: CHECK_RESULTS.passed, attempts: [{ at: 1794970100, result: CHECK_RESULTS.failed, exit: 1, reason: "item gate" }, { at: 1794970200, result: CHECK_RESULTS.passed, exit: 0, reason: "item gate" }] },
      { command: "npm run lint", itemId: "b2bb", result: CHECK_RESULTS.failed, attempts: [{ at: 1794971000, result: CHECK_RESULTS.failed, exit: 2, reason: "item gate" }] },
      { command: "npm test", itemId: "b2bb", result: CHECK_RESULTS.notVerified, attempts: [] },
      { command: "npm run lint", itemId: "c3cc", result: CHECK_RESULTS.notVerified, attempts: [] },
      { command: "npm test", itemId: "c3cc", result: CHECK_RESULTS.notVerified, attempts: [] },
    ], checking: null,
    review: {
      findings: [
        { kind: FINDING_KINDS.finished, itemId: "a1aa", receiptId: "01-write-it-a1aa", decisionId: null, title: `Write it for ${title}.`, note: null },
        { kind: FINDING_KINDS.failed, itemId: "b2bb", receiptId: "02-check-it-b2bb", decisionId: null, title: `Check it for ${title}.`, note: "npm run lint" },
        { kind: FINDING_KINDS.finished, itemId: "b2bb", receiptId: "02-check-it-b2bb", decisionId: null, title: `Check it for ${title}.`, note: null },
        { kind: FINDING_KINDS.unverified, itemId: "b2bb", receiptId: "02-check-it-b2bb", decisionId: null, title: `Check it for ${title}.`, note: "npm test" },
        { kind: FINDING_KINDS.failed, itemId: "c3cc", receiptId: null, decisionId: null, title: `Ship it for ${title}.`, note: null },
        { kind: FINDING_KINDS.needsDecision, itemId: "b2bb", receiptId: "02-check-it-b2bb", decisionId: `d${projectId}`, title: `Keep the name in ${title}`, note: null },
      ],
      first: ["02-check-it-b2bb", "01-write-it-a1aa"],
      recordedOrder: true,
    },
    ...over,
  });
};

/** Six shifts across two projects: two at once in one project, the same names in the other, and the same name filed twice. */
const SHIFTS: Readonly<Record<string, Readonly<Record<string, ShiftDetail>>>> = {
  p1: {
    "export-notes": shiftOf("p1", "export-notes", "Harbor export", {
      state: SHIFT_STATES.armed,
      review: { ...shiftOf("p1", "export-notes", "Harbor export").review, recordedOrder: false },
      evidence: [
        { id: "e1", path: ".nightshift/shifts/export-notes/receipts/01-write-it-a1aa/works.png", kind: EVIDENCE_KINDS.file },
        { id: "e2", path: ".nightshift/shifts/export-notes/receipts/02-check-it-b2bb/works.png", kind: EVIDENCE_KINDS.file },
      ],
    }),
    "tidy-logs": shiftOf("p1", "tidy-logs", "Harbor tidy", { state: SHIFT_STATES.armed }),
    "2026-11-18~export-notes": shiftOf("p1", "2026-11-18~export-notes", "Harbor export, filed by date"),
    "2026-11-28-export-notes-shift-2~export-notes": shiftOf("p1", "2026-11-28-export-notes-shift-2~export-notes", "Harbor export, filed again"),
  },
  p2: {
    "export-notes": shiftOf("p2", "export-notes", "Keel export"),
    "tidy-logs": shiftOf("p2", "tidy-logs", "Keel tidy"),
  },
};

/** Earlier ids of filed shifts, which the server still answers to with the shift as it is now. */
const EARLIER_IDS: Readonly<Record<string, string>> = { "2026-11-28~export-notes": "2026-11-28-export-notes-shift-2~export-notes" };

const receiptText = (projectId: string, shiftId: string, receiptId: string): string =>
  receiptId.startsWith("morning-")
    ? `# Morning receipt\n\n## How it ended\n\n- Shift: a11ce001\n- Ending: done\n\n## Items\n\n- [1. Write it.](./01-write-it-a1aa.md) — ticked\n`
    : `# ${receiptId.slice(1, 2)}. A receipt\n\nWritten in ${projectId} for ${shiftId}: ${receiptId}.\n\n## Evidence\n\n![It works](./${receiptId}/works.png)\n![It is gone](./${receiptId}/gone.png)\n![It broke](./${receiptId}/broke.png)\n\nThe three pictures above.\n`;

let asked: string[];
/** Answers a shift's own request later, so a test can leave the shift before it arrives. */
let held: Map<string, (response: Response) => void>;
let timelineImage: number;
let restored: boolean;

/** What the watchman noted in the folder of each shift, by the path of its record. */
const NOTED = { "The running one was revived": "shifts/export-notes/inbox/decisions/revived-aa01.md", "The filed one was revived": "archive/2026-11-18/shifts/export-notes/inbox/decisions/revived-aa02.md" };

const answer = (url: string): Response | Promise<Response> => {
  asked.push(url);
  const [, projectId = "", shiftId = "", rest = ""] = /^\/api\/projects\/([^/]+)\/shifts\/([^/]+)(.*)$/.exec(url) ?? [];
  const named = decodeURIComponent(shiftId);
  const shift = SHIFTS[projectId]?.[EARLIER_IDS[named] ?? named];
  if (url === "/api/projects") return json({ listPath: "/list", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }, { id: "p2", name: "keel", path: "/work/keel", state: "ready" }] });
  if (url.endsWith("/decisions")) {
    const id = /projects\/([^/]+)\//.exec(url)?.[1] ?? "";
    const question = { id: `d${id}`, title: `Keep the name in ${id}`, kind: "decision", status: "open", state: "open", shift: "export-notes", item: "b2bb", by: "", computer: "", created: "2026-11-18 07:05 (UTC+04:00)", answered: "", answeredAt: "", answer: "", archived: false, notice: false, text: "Keep it?\n\n**Default:** keep it.", path: "inbox/decisions/keep-dddd.md", receipt: null, ask: null, itemTitle: null, followUp: false, priority: null, tags: [] };
    return json({ decisions: [question, ...Object.entries(NOTED).map(([title, path]) => ({ ...question, id: path.slice(-7, -3), title, path, kind: "notice", notice: true }))] });
  }
  if (shift === undefined) return json({ error: "not-found" }, 404);
  if (rest === "") {
    if (!held.has(url)) return json(shift);
    return new Promise<Response>((resolve) => { held.set(url, resolve); });
  }
  if (rest === "/timeline") {
    return json({ projectId, shiftId: shift.id, events: [
      { id: "e1", kind: TIMELINE_KINDS.start, at: "2026-11-18T06:00:00+04:00", itemId: null, decisionId: null, title: null, role: null, number: null, failed: false, left: null, said: null },
      { id: "e2", kind: TIMELINE_KINDS.itemFinished, at: "2026-11-18T07:00:00+04:00", itemId: "a1aa", decisionId: null, title: "Write it.", role: null, number: null, failed: false, left: null, said: null },
    ], decisions: { parked: 0, answered: 0 }, after: {}, seats: [] });
  }
  if (rest.endsWith("/commands")) return Response.json({ groups: [], discrepancies: [] });
  if (rest.startsWith("/receipts/")) {
    const id = rest.slice("/receipts/".length);
    const link = shift.receipts.find((receipt) => receipt.id === id);
    return link === undefined ? json({ error: "not-found" }, 404) : json({ ...link, markdown: receiptText(projectId, shift.id, id) });
  }
  if (rest.startsWith("/images/timeline.svg")) return new Response(null, { status: timelineImage });
  if (rest.includes("/gone.png")) return new Response(null, { status: restored ? 200 : 404 });
  if (rest.includes("/broke.png")) return new Response("half an image", { status: 200 });
  return new Response(null, { status: 204 });
};

const routerAt = (path: string) => createMemoryRouter([{ path: SHIFTS_PAGE_PATHS.shift, element: <ShiftPage /> }], { initialEntries: [path] });

const renderAt = (path: string) => renderWithProviders(<RouterProvider router={routerAt(path)} />);

const open = (path: string) => {
  const router = routerAt(path);
  renderWithProviders(<RouterProvider router={router} />);
  return router;
};

const pageOf = async (shiftId: string) => {
  await waitFor(() => { expect(screen.getByTestId("shift-page")).toHaveAttribute("data-shift", shiftId); });
  return screen.getByTestId("shift-page");
};

describe("a shift's records, opened organised", () => {
  beforeEach(() => {
    asked = [];
    held = new Map();
    timelineImage = 200;
    restored = false;
    stubFetch(({ url }) => answer(url));
  });

  afterEach(() => vi.unstubAllGlobals());

  it("shows the shift log on its own tab as a timeline, never as a block of Markdown", async () => {
    open("/projects/p1/shifts/2026-11-18~export-notes?section=log");
    const page = await pageOf("2026-11-18~export-notes");
    const entries = within(await within(page).findByTestId("shift-log")).getAllByTestId("log-entry");
    expect(entries).toHaveLength(3);
    expect(entries[0]).toHaveTextContent("shift started");
    expect(entries[0]).toHaveTextContent("run export-notes");
    expect(entries[0]).toHaveTextContent("Nov 18, 2026");
    expect(entries[0]?.textContent).not.toContain("(UTC+04:00)");
    expect(within(page).queryByTestId("snag-card")).toBeNull();
    expect(page.querySelector("pre")).toBeNull();
    expect(page.textContent).not.toContain("# Shift log");
    expect(within(page).getByRole("link", { name: "Open the file" })).toHaveAttribute("href", "/api/projects/p1/record-files/.nightshift/archive/2026-11-18/shifts/export-notes/run/shift-log.md");
  });

  it("shows each finding on its own card in the findings tab, without the shift log", async () => {
    open("/projects/p1/shifts/2026-11-18~export-notes?section=findings");
    const page = await pageOf("2026-11-18~export-notes");
    const snags = await within(page).findAllByTestId("snag-card");
    expect(snags).toHaveLength(2);
    expect(snags[1]).toHaveTextContent("The export skipped hidden files");
    expect(snags[1]).toHaveTextContent("see the receipt");
    expect(snags[1]).toHaveTextContent("Open");
    expect(within(page).getByRole("link", { name: "the receipt" })).toHaveAttribute("href", "/api/projects/p1/record-files/.nightshift/archive/2026-11-18/shifts/export-notes/receipts/01-export.md");
    expect(within(page).queryByTestId("shift-log")).toBeNull();
    expect(within(page).getByRole("link", { name: "Open the file" })).toHaveAttribute("href", "/api/projects/p1/record-files/.nightshift/archive/2026-11-18/shifts/export-notes/inbox/snag-log.md");

    await userEvent.click(within(page).getByRole("button", { name: /: Findings$/ }));
    const full = await screen.findByTestId("record-full");
    expect(within(full).getAllByTestId("snag-card")).toHaveLength(2);
    await userEvent.keyboard("{ArrowRight}");
    expect(within(full).queryByTestId("shift-log")).toBeNull();
  });

  it.each([
    ["export-notes", "The running one was revived"],
    ["2026-11-18~export-notes", "The filed one was revived"],
  ])("shows on %s only what the watchman noted there, also when another shift had its name", async (shiftId, noted) => {
    open(`/projects/p1/shifts/${shiftId}?section=decisions`);
    const page = await pageOf(shiftId);
    const notices = await within(page).findAllByTestId("decision-notice");
    expect(notices).toHaveLength(1);
    expect(notices[0]).toHaveTextContent(noted);
  });

  it("moves through the shift's receipts in full view with the arrows and the keys, shows the place, and returns to the page on Escape", async () => {
    open("/projects/p1/shifts/export-notes?section=receipts");
    const page = await pageOf("export-notes");
    // Receipts read in item order, then the morning page, whatever order the files sort in.
    expect(within(page).getAllByTestId("receipt-row").map((row) => row.textContent)).toEqual([
      expect.stringContaining("1. Write it for Harbor export."),
      expect.stringContaining("2. Check it for Harbor export."),
      expect.stringContaining("Morning report"),
    ]);
    await userEvent.click(within(within(page).getAllByTestId("receipt-row")[0] ?? page).getByRole("button", { name: "1. Write it for Harbor export." }));
    const full = await screen.findByTestId("record-full");
    expect(await within(full).findByText(/Written in p1 for export-notes: 01-write-it-a1aa\./)).toBeInTheDocument();
    expect(screen.getByTestId("record-place")).toHaveTextContent("1 of 3");

    await userEvent.keyboard("{ArrowRight}");
    expect(await screen.findByText(/Written in p1 for export-notes: 02-check-it-b2bb\./)).toBeInTheDocument();
    expect(screen.getByTestId("record-place")).toHaveTextContent("2 of 3");
    await userEvent.click(screen.getByRole("button", { name: "Next record" }));
    expect(await screen.findByTestId("summary-cards")).toHaveTextContent("How it ended");
    expect(screen.getByTestId("record-place")).toHaveTextContent("3 of 3");
    await userEvent.keyboard("{ArrowLeft}{ArrowLeft}");
    expect(await screen.findByText(/01-write-it-a1aa\./)).toBeInTheDocument();
    expect(screen.getByTestId("record-full").querySelector("pre")).toBeNull();

    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
    expect(within(await pageOf("export-notes")).getAllByTestId("receipt-row")).toHaveLength(3);
  });

  it("opens every receipt's evidence from the receipts section, and loads the receipts only when asked", async () => {
    open("/projects/p1/shifts/export-notes?section=receipts");
    const page = await pageOf("export-notes");
    expect(asked.filter((url) => url.includes("/receipts/"))).toEqual([]);
    await userEvent.click(within(page).getByTestId("all-evidence"));
    const viewer = await screen.findByTestId("evidence-viewer");
    expect(asked.filter((url) => url.includes("/receipts/") && !url.endsWith("/commands")).toSorted()).toEqual([
      "/api/projects/p1/shifts/export-notes/receipts/01-write-it-a1aa",
      "/api/projects/p1/shifts/export-notes/receipts/02-check-it-b2bb",
      "/api/projects/p1/shifts/export-notes/receipts/morning-2026-11-18-a11ce001",
    ]);
    expect(within(viewer).getByTestId("evidence-viewer-item")).toHaveTextContent("1. Write it for Harbor export.");
    expect(within(viewer).getByTestId("evidence-place")).toHaveTextContent("1 of 6");
    await userEvent.click(within(viewer).getByRole("button", { name: "Next" }));
    expect(within(viewer).getByTestId("evidence-place")).toHaveTextContent("2 of 6");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("evidence-viewer")).toBeNull(); });
    expect(within(await pageOf("export-notes")).getByTestId("all-evidence")).toBeInTheDocument();
  });

  it("closes the evidence viewer on Escape and leaves the receipt it opened from", async () => {
    open("/projects/p1/shifts/export-notes?section=receipts");
    const page = await pageOf("export-notes");
    await userEvent.click(within(within(page).getAllByTestId("receipt-row")[0] ?? page).getByRole("button", { name: "1. Write it for Harbor export." }));
    const receipt = await screen.findByTestId("record-full");
    await userEvent.click(await within(receipt).findByRole("button", { name: "Open It works" }));
    expect(await screen.findByTestId("evidence-viewer")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("evidence-viewer")).toBeNull(); });
    expect(screen.getByTestId("record-full")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByRole("dialog")).toBeNull(); });
  });

  it("opens the receipt a link names", async () => {
    open("/projects/p1/shifts/export-notes?highlight=receipt%3A02-check-it-b2bb");
    const full = await screen.findByTestId("record-full");
    expect(await within(full).findByText(/Written in p1 for export-notes: 02-check-it-b2bb\./)).toBeInTheDocument();
  });

  it("shows each gate's history across the shift's items, with every attempt, and what never ran as not verified", async () => {
    open("/projects/p1/shifts/export-notes?section=gates");
    const page = await pageOf("export-notes");
    const rows = within(await within(page).findByTestId("gate-history")).getAllByTestId("gate-row");
    const read = (row: HTMLElement) => [
      row.getAttribute("data-command"),
      within(row).getAllByTestId("gate-cell").map((cell) => [cell.getAttribute("data-item") ?? "shift", cell.querySelector("td:nth-child(2) [data-result]")?.getAttribute("data-result"), cell.querySelectorAll('[data-testid="check-attempts"] li').length]),
    ];
    expect(rows.map(read)).toEqual([
      ["npm run lint", [["a1aa", CHECK_RESULTS.passed, 1], ["b2bb", CHECK_RESULTS.failed, 1], ["c3cc", CHECK_RESULTS.notVerified, 0]]],
      ["npm test", [["shift", CHECK_RESULTS.passed, 1], ["a1aa", CHECK_RESULTS.passed, 2], ["b2bb", CHECK_RESULTS.notVerified, 0], ["c3cc", CHECK_RESULTS.notVerified, 0]]],
    ]);
    await userEvent.click(within(rows[0] ?? page).getByRole("button", { name: "2. Check it for Harbor export." }));
    expect(await screen.findByText(/Written in p1 for export-notes: 02-check-it-b2bb\./)).toBeInTheDocument();
  });

  it("summarises a running shift as progress and an ended one as the morning review, each finding linked to its own record", async () => {
    const router = open("/projects/p1/shifts/export-notes");
    const page = await pageOf("export-notes");
    const review = within(page).getByTestId("shift-review");
    expect(review).toHaveAttribute("data-mode", "progress");
    expect(within(page).getByText("Progress so far")).toBeInTheDocument();
    expect(within(review).getByText("suggested order")).toBeInTheDocument();
    // Each group is a tile with its count; pressing one lists its cards in a dialog.
    const tiles = within(review).getAllByTestId("review-group");
    expect(tiles.map((tile) => [tile.getAttribute("data-kind"), tile.querySelector('[data-part="count"]')?.textContent])).toEqual([
      [FINDING_KINDS.failed, "2"],
      [FINDING_KINDS.needsDecision, "1"],
      [FINDING_KINDS.unverified, "1"],
      [FINDING_KINDS.finished, "2"],
    ]);
    const listOf = async (kind: string): Promise<HTMLElement> => {
      const tile = tiles.find((candidate) => candidate.getAttribute("data-kind") === kind);
      if (tile === undefined) throw new Error(`the ${kind} tile is missing`);
      await userEvent.click(tile);
      const list = await screen.findByTestId("review-findings");
      await waitFor(() => { expect(list).toHaveAttribute("data-kind", kind); });
      return list;
    };
    const recordsIn = (list: HTMLElement): (string | null)[] => within(list).getAllByTestId("shift-finding").map((finding) => finding.getAttribute("data-record"));
    expect(within(review).getAllByTestId("review-step").map((step) => step.textContent)).toEqual(["2. Check it for Harbor export.", "1. Write it for Harbor export."]);

    const failed = await listOf(FINDING_KINDS.failed);
    expect(recordsIn(failed)).toEqual(["02-check-it-b2bb", ""]);
    // A stopped item without a receipt is named, and links nowhere.
    expect(within(failed).queryByRole("button", { name: "3. Ship it for Harbor export." })).toBeNull();
    expect(within(failed).getByText("3. Ship it for Harbor export.")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(recordsIn(await listOf(FINDING_KINDS.finished))).toEqual(["01-write-it-a1aa", "02-check-it-b2bb"]);
    await userEvent.keyboard("{Escape}");

    // A card opens its own record over the list; closing the record comes back to the card it was opened from.
    const unverified = await listOf(FINDING_KINDS.unverified);
    expect(recordsIn(unverified)).toEqual(["02-check-it-b2bb"]);
    expect(within(unverified).getByTestId("shift-finding")).toHaveTextContent("npm test");
    const card = within(unverified).getByRole("button", { name: "2. Check it for Harbor export." });
    await userEvent.click(card);
    expect(await screen.findByText(/Written in p1 for export-notes: 02-check-it-b2bb\./)).toBeInTheDocument();
    // The two dialogs share a level, so the one drawn later is the one in view.
    expect(unverified.compareDocumentPosition(screen.getByTestId("record-full")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("record-full")).toBeNull(); });
    expect(unverified).toBeInTheDocument();
    await waitFor(() => { expect(card).toHaveFocus(); });
    await userEvent.keyboard("{Escape}");
    const unverifiedTile = tiles.find((tile) => tile.getAttribute("data-kind") === FINDING_KINDS.unverified);
    await waitFor(() => { expect(unverifiedTile).toHaveFocus(); });

    const waiting = await listOf(FINDING_KINDS.needsDecision);
    await userEvent.click(await within(waiting).findByRole("button", { name: "Keep the name in p1" }));
    const decision = await waitFor(() => {
      const open = screen.getByTestId("decision-view").closest<HTMLElement>('[role="dialog"]');
      if (open === null) throw new Error("the decision is not in a dialog");
      return open;
    });
    expect(within(decision).getByTestId("decision-applied")).toHaveTextContent("keep it.");
    expect(within(decision).getByRole("button", { name: "Approve" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => { expect(screen.queryByTestId("decision-view")).toBeNull(); });
    expect(waiting).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");

    await router.navigate("/projects/p1/shifts/2026-11-18~export-notes");
    const filed = await pageOf("2026-11-18~export-notes");
    expect(within(filed).getByTestId("shift-review")).toHaveAttribute("data-mode", "morning");
    expect(within(filed).getByText("Morning review")).toBeInTheDocument();
    expect(within(filed).getByText("the shift's own order")).toBeInTheDocument();
  });

  it("opens a shift from a link that holds its earlier id, at the part the link names, under the id it has now", async () => {
    const router = open("/projects/p1/shifts/2026-11-28~export-notes?section=log");
    await pageOf("2026-11-28-export-notes-shift-2~export-notes");
    expect(screen.getByText("Harbor export, filed again")).toBeInTheDocument();
    expect(decodeURIComponent(router.state.location.pathname)).toBe("/projects/p1/shifts/2026-11-28-export-notes-shift-2~export-notes");
    expect(router.state.location.search).toBe("?section=log");
    expect(router.state.historyAction).toBe("REPLACE");
  });

  it("keeps each of six shifts' summary and links to its own project and shift, through a switch during a load and a saved link", async () => {
    const slow = "/api/projects/p1/shifts/tidy-logs";
    held.set(slow, () => undefined);
    const router = open("/projects/p1/shifts/tidy-logs");
    await waitFor(() => { expect(asked).toContain(slow); });
    // The person leaves for the same-named shift of another project before the first one has answered.
    await router.navigate("/projects/p2/shifts/tidy-logs");
    held.get(slow)?.(json(SHIFTS.p1?.["tidy-logs"]));
    await screen.findByText("Keel tidy");
    const keel = await pageOf("tidy-logs");
    expect(within(keel).queryByText(/Harbor/)).toBeNull();
    await userEvent.click(within(within(keel).getByTestId("review-first")).getByRole("button", { name: "1. Write it for Keel tidy." }));
    expect(await screen.findByText(/Written in p2 for tidy-logs: 01-write-it-a1aa\./)).toBeInTheDocument();

    for (const [projectId, shifts] of Object.entries(SHIFTS)) {
      for (const shift of Object.values(shifts)) {
        await router.navigate(`/projects/${projectId}/shifts/${encodeURIComponent(shift.id)}`);
        await screen.findByText(shift.title);
        const page = await pageOf(shift.id);
        // A record open in the shift just left does not follow the person here.
        expect(screen.queryByRole("dialog")).toBeNull();
        expect(within(page).getAllByTestId("review-step").map((step) => step.textContent)).toEqual([`2. Check it for ${shift.title}.`, `1. Write it for ${shift.title}.`]);
        const before = asked.length;
        await userEvent.click(within(within(page).getByTestId("review-first")).getByRole("button", { name: `2. Check it for ${shift.title}.` }));
        expect(await screen.findByText(new RegExp(`Written in ${projectId} for ${shift.id.replaceAll(/[.*+?^${}()|[\]\\]/g, "\\$&")}: 02-check-it-b2bb\\.`))).toBeInTheDocument();
        expect(asked.slice(before).filter((url) => url.includes("/receipts/") && !url.endsWith("/commands"))).toEqual([`/api/projects/${projectId}/shifts/${encodeURIComponent(shift.id)}/receipts/02-check-it-b2bb`]);
      }
    }
  });

  it("opens a filed shift from a saved link, whichever archive folder holds it", async () => {
    open(`/projects/p1/shifts/${encodeURIComponent("2026-11-28-export-notes-shift-2~export-notes")}?section=receipts`);
    const page = await pageOf("2026-11-28-export-notes-shift-2~export-notes");
    expect(screen.getByText("Harbor export, filed again")).toBeInTheDocument();
    expect(within(page).getByTestId("archived")).toBeInTheDocument();
    await userEvent.click(within(within(page).getAllByTestId("receipt-row")[0] ?? page).getByRole("button", { name: "1. Write it for Harbor export, filed again." }));
    expect(await screen.findByText(/Written in p1 for 2026-11-28-export-notes-shift-2~export-notes: 01-write-it-a1aa\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Open the file" })).toHaveAttribute(
      "href",
      "/api/projects/p1/record-files/.nightshift/archive/2026-11-28-export-notes-shift-2/shifts/export-notes/receipts/01-write-it-a1aa.md",
    );
  });

  it("says where an archived shift's open work went, and shows the answer once a moved decision has one", async () => {
    const filedAs = "2026-11-18~export-notes";
    const reference = { status: "open", filedOn: "2026-11-18" };
    const archived = shiftOf("p1", filedAs, "Harbor export", {
      carried: [
        { ...reference, kind: CARRIED_KINDS.item, title: "Ship it", itemId: "c3cc", recordId: "e5ee", path: ".nightshift/staging/drafts/ship-it-e5ee.md" },
        { ...reference, kind: CARRIED_KINDS.decision, title: "Keep the name in p1", itemId: null, recordId: "dp1", path: ".nightshift/inbox/decisions/keep-the-name-dp1.md" },
      ],
      review: { findings: [], first: [], recordedOrder: true },
    });
    let answered = {};
    stubFetch(async ({ url }) => {
      if (url === `/api/projects/p1/shifts/${encodeURIComponent(filedAs)}`) return json(archived);
      if (!url.endsWith("/decisions")) return answer(url);
      const { decisions } = (await (await answer(url)).json()) as DecisionsResponse;
      return json({ decisions: decisions.map((decision) => (decision.id === "dp1" ? { ...decision, ...answered } : decision)) });
    });
    const { unmount } = renderAt(`/projects/p1/shifts/${encodeURIComponent(filedAs)}`);
    const page = within(await pageOf(filedAs));
    expect(page.getByText("2 done, 1 moved to Drafts")).toBeInTheDocument();
    const [done, , moved] = page.getAllByTestId("shift-item");
    expect(done).toHaveTextContent("Done");
    expect(moved).not.toHaveTextContent("Stopped");
    const draft = page.getByRole("link", { name: "Moved to Drafts" });
    expect(moved).toContainElement(draft);
    expect(draft).toHaveAttribute("href", "/projects/p1?tab=drafts&highlight=draft%3Ae5ee");
    unmount();

    const decisionsAt = `/projects/p1/shifts/${encodeURIComponent(filedAs)}?section=decisions`;
    const waiting = renderAt(decisionsAt);
    const card = within(await screen.findByTestId("decision-card"));
    expect(card.getByRole("link", { name: "Moved to the project's Decisions" })).toHaveAttribute("href", "/projects/p1?tab=decisions&highlight=decision%3Adp1");
    expect(card.queryByRole("button", { name: "Approve" })).toBeNull();
    waiting.unmount();

    answered = { state: DECISION_STATES.answered, status: "answered", answer: "Keep it short." };
    renderAt(decisionsAt);
    expect(await screen.findByTestId("decision-answer-text")).toHaveTextContent("Keep it short.");
    expect(screen.queryByTestId("decision-moved")).toBeNull();
  });

  it("keeps a missing image and a failed one in place beside a working one, and clears them on another record", async () => {
    open("/projects/p1/shifts/export-notes?section=receipts");
    const page = await pageOf("export-notes");
    await userEvent.click(within(within(page).getAllByTestId("receipt-row")[0] ?? page).getByRole("button", { name: "1. Write it for Harbor export." }));
    const full = await screen.findByTestId("record-full");
    const settle = async (inside: HTMLElement) => {
      const frames = await within(inside).findAllByTestId("evidence-image");
      const [works, gone, broke] = frames.map((frame) => within(frame).queryByRole("img"));
      if (works) fireEvent.load(works);
      if (gone) fireEvent.error(gone);
      if (broke) fireEvent.error(broke);
      await waitFor(() => { expect(within(inside).getAllByTestId("evidence-image").map((frame) => frame.getAttribute("data-state"))).toEqual(["shown", "missing", "failed"]); });
      return within(inside).getAllByTestId("evidence-image");
    };
    const check = (frames: HTMLElement[]) => {
      expect(frames.map((frame) => frame.textContent)).toEqual([
        expect.stringMatching(/It works.*01-write-it-a1aa\/works\.png/),
        expect.stringMatching(/This file is not in the shift's records\..*It is gone.*01-write-it-a1aa\/gone\.png/),
        expect.stringMatching(/The image is there but did not load\..*It broke.*01-write-it-a1aa\/broke\.png/),
      ]);
    };
    check(await settle(full));
    expect(within(full).getByText("The three pictures above.")).toBeInTheDocument();

    // The file comes back, and trying again shows it.
    restored = true;
    const frames = within(full).getAllByTestId("evidence-image");
    await userEvent.click(within(frames[1] ?? full).getByRole("button", { name: "Try again" }));
    fireEvent.load(within(frames[1] ?? full).getByRole("img"));
    expect(frames[1]).toHaveAttribute("data-state", "shown");
    expect(frames[1]).toHaveTextContent("It is gone");
    restored = false;

    // The next record starts clean: nothing of the last one's errors.
    await userEvent.keyboard("{ArrowRight}");
    await screen.findByText(/02-check-it-b2bb\./);
    const next = within(screen.getByTestId("record-full")).getAllByTestId("evidence-image");
    expect(next.map((frame) => frame.getAttribute("data-state"))).toEqual(["loading", "loading", "loading"]);
    expect(within(screen.getByTestId("record-full")).queryByRole("alert")).toBeNull();
    expect(next[1]).toHaveTextContent("02-check-it-b2bb/gone.png");
  });

  it("shows the shift's moments whether its timeline picture loads, fails or was never drawn", async () => {
    timelineImage = 500;
    const router = open("/projects/p1/shifts/export-notes?section=timeline");
    const page = await pageOf("export-notes");
    const failed = await within(page).findByTestId("evidence-image");
    fireEvent.error(within(failed).getByRole("img"));
    await waitFor(() => { expect(within(page).getByTestId("evidence-image")).toHaveAttribute("data-state", "failed"); });
    expect(within(page).getByRole("alert")).toHaveTextContent("The image is there but did not load.");
    expect(within(page).getByRole("button", { name: "Try again" })).toBeInTheDocument();
    expect(within(page).getByText("Shift started")).toBeInTheDocument();
    expect(within(page).getByText("Item finished")).toBeInTheDocument();

    // Another shift never drew the optional picture: nothing is wrong, and its moments are all there.
    timelineImage = 404;
    await router.navigate("/projects/p2/shifts/export-notes?section=timeline");
    await screen.findByText("Keel export");
    const other = await pageOf("export-notes");
    fireEvent.error(within(await within(other).findByTestId("evidence-image")).getByRole("img"));
    await waitFor(() => { expect(within(other).queryByTestId("evidence-image")).toBeNull(); });
    expect(within(other).queryByRole("alert")).toBeNull();
    expect(within(other).getByText("Shift started")).toBeInTheDocument();
    expect(within(other).getByText("Item finished")).toBeInTheDocument();
  });
});
