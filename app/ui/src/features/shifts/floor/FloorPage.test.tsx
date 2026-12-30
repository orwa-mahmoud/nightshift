import type { ShiftDetail } from "@contracts/shifts";
import type { TimelineKind, TimelineResponse } from "@contracts/timeline";
import { ActionCatalog } from "@shared/catalog/catalog";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../../test/render";
import { NO_LABELS, stubFetch } from "../../../../test/fetch-stub";
import type { Stage } from "./stage";
import { TOLD_ITEMS, TOLD_TIMELINE, toldAt } from "./activity.fixture";
import { DECISION_ID, SIX_ITEMS, SIX_TIMELINE } from "./six-shifts.fixture";

const shown: Stage[] = [];
/** Whether each of them was acted out from the one before. */
const acted: boolean[] = [];
const direct = vi.fn();
const scenes = vi.fn();
const heard: ((event: unknown) => void)[] = [];

vi.mock("@shared/api/use-app-events", () => ({ useAppEvents: (listener: (event: unknown) => void) => { heard.push(listener); }, useAppStreamOpened: () => undefined }));

// jsdom has no WebGL: the scene is replaced by one that records what the page asks it to show.
vi.mock("./floor-scene", () => ({
  FloorScene: class {
    readonly busy = false;
    pace = 1;
    readonly build = vi.fn();
    constructor() {
      scenes();
    }
    show(stage: Stage, moved: boolean): void {
      shown.push(stage);
      acted.push(moved);
    }
    readonly follow = vi.fn();
    readonly repaint = vi.fn();
    readonly direct = direct;
    readonly setTime = vi.fn();
    readonly dispose = vi.fn();
  },
}));

const { FloorPage } = await import("./FloorPage");

const SHIFT = {
  id: "2026-11-18~export-notes",
  place: "filed",
  archive: "2026-11-18",
  filedOn: "2026-11-18",
  role: "coordinator",
  number: null,
  parentId: null,
  itemId: null,
  state: "ended",
  title: "Export notes to a folder",
  open: 0,
  ticked: 2,
  stopped: 0,
  closed: 0,
  openItemId: null,
  tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 },
  models: [],
  time: { workingSeconds: 0, pausedSeconds: 0 }, itemTitles: [], pause: null, leaves: null, carried: [],
  items: [
    { number: 1, id: "w1ex", title: "Write the folder export.", state: "ticked", closing: null, ownerMarked: false, receiptId: "01-write", criteria: [], builder: null },
    { number: 2, id: "n2co", title: "Keep the column heading.", state: "ticked", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
  ],
  receipts: [{ id: "01-write", itemId: "w1ex", path: ".nightshift/archive/2026-11-18/shifts/export-notes/receipts/01-write.md", kind: "receipt" }],
  evidence: [],
  snags: null,
  messages: null,
  shiftLog: null,
  agents: [],
  checks: [], checking: null,
  review: { findings: [], first: [], recordedOrder: false },
  reviews: [],
  agentReviews: [],
  competitions: [],
  waitingChanges: [],
} satisfies ShiftDetail;

const moment = (time: string, kind: TimelineKind, itemId: string | null = null, decisionId: string | null = null) => ({
  id: `${kind}:${time}`,
  kind,
  at: `2026-11-18T${time}:00+04:00`,
  itemId,
  decisionId,
  title: null,
  role: null,
  number: null,
  failed: false, left: null, said: null,
});

const TIMELINE = {
  projectId: "p1",
  shiftId: SHIFT.id,
  events: [moment("06:00", "start"), moment("06:00", "item-started", "w1ex"), moment("07:10", "usage-limit"), moment("07:30", "revival", "n2co"), moment("08:30", "clock-out")],
  decisions: { parked: 0, answered: 0 },
  after: {},
  seats: [],
  records: [],
} satisfies TimelineResponse;

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });

describe("the shift floor", () => {
  beforeEach(() => {
    shown.length = 0;
    acted.length = 0;
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) return json(TIMELINE);
      if (url.endsWith("/decisions")) return json({ decisions: [] });
      if (url === "/api/projects") return json({ listPath: "/x", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url.endsWith("/commands")) return json({ groups: [], discrepancies: [] });
      if (url.includes("/receipts/")) return json({ id: "01-write", itemId: "w1ex", path: ".nightshift/archive/2026-11-18/shifts/export-notes/receipts/01-write.md", kind: "receipt", markdown: "# 1. Write the folder export.\n\nDone." });
      return json(SHIFT);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  const start = (): ActionCatalog => {
    const catalog = new ActionCatalog();
    const router = createMemoryRouter([{ path: "/projects/:projectId/shifts/:shiftId/floor", element: <FloorPage /> }], { initialEntries: [`/projects/p1/shifts/${SHIFT.id}/floor`] });
    renderWithProviders(<RouterProvider router={router} />, { catalog });
    return catalog;
  };

  it("starts afresh on the floor of another shift, without the moments or the place of the one before", async () => {
    stubFetch(({ url }) => {
      if (url.includes("/shifts/second/timeline")) return json({ ...TIMELINE, shiftId: "second", events: [moment("09:00", "start"), moment("09:10", "item-finished", "w1ex")] });
      if (url.endsWith("/timeline")) return json(TIMELINE);
      if (url.endsWith("/decisions")) return json({ decisions: [] });
      if (url === "/api/projects") return json({ listPath: "/x", projects: [] });
      return json(url.includes("/shifts/second") ? { ...SHIFT, id: "second", title: "The second shift" } : SHIFT);
    });
    const router = createMemoryRouter([{ path: "/projects/:projectId/shifts/:shiftId/floor", element: <FloorPage /> }], { initialEntries: [`/projects/p1/shifts/${SHIFT.id}/floor`] });
    renderWithProviders(<RouterProvider router={router} />);
    expect(await screen.findAllByTestId("floor-moment")).toHaveLength(5);
    act(() => { heard.at(-1)?.({ type: "timeline", projectId: "p1", shiftId: SHIFT.id, event: moment("08:00", "item-finished", "w1ex") }); });
    expect(screen.getAllByTestId("floor-moment")).toHaveLength(6);
    const [first] = screen.getAllByTestId("floor-moment");
    if (first !== undefined) await userEvent.click(first);
    await act(() => router.navigate("/projects/p1/shifts/second/floor"));
    expect(await screen.findByRole("heading", { name: "The second shift" })).toBeInTheDocument();
    const second = await screen.findAllByTestId("floor-moment");
    expect(second).toHaveLength(2);
    expect(second.at(-1)).toHaveAttribute("aria-current", "step");
  });

  describe("when an agent joins a running shift", () => {
    const seated = (stage: Stage | undefined) => stage?.actors.filter(({ seat }) => seat !== null) ?? [];
    /** Opens a running shift with one item begun, and has a Builder join it once `sitting` people are at a desk. */
    const join = async (sitting: number, more: object = {}): Promise<number> => {
      const running = { ...SHIFT, place: "current", archive: null, filedOn: null, state: "armed", ...more };
      const joined = { ...moment("06:20", "agent-joined", "w1ex"), role: "builder" };
      const events = [moment("06:00", "start"), moment("06:00", "item-started", "w1ex")];
      let told: readonly unknown[] = events;
      stubFetch(({ url }) => {
        if (url.endsWith("/timeline")) return json({ ...TIMELINE, events: told });
        if (url.endsWith("/decisions")) return json({ decisions: [] });
        if (url === "/api/projects") return json({ listPath: "/x", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
        if (url.endsWith("/commands")) return json({ groups: [], discrepancies: [] });
        return json(running);
      });
      start();
      await waitFor(() => {
        expect(shown.at(-1)?.desks.length).toBeGreaterThan(0);
        expect(seated(shown.at(-1))).toHaveLength(sitting);
      });
      const rooms = scenes.mock.calls.length;
      told = [...events, joined];
      act(() => { heard.at(-1)?.({ type: "timeline", projectId: "p1", shiftId: SHIFT.id, event: joined }); });
      await waitFor(() => { expect(seated(shown.at(-1))).toHaveLength(sitting + 1); });
      return rooms;
    };

    it("has it come in from the moment before, in the scene already on show", async () => {
      const rooms = await join(1);
      const first = shown.findIndex((stage) => seated(stage).length === 2);
      expect([acted[first], seated(shown[first - 1]).length, scenes.mock.calls.length]).toEqual([true, 1, rooms]);
    });

    it("keeps open what a person opened for an agent when that agent leaves", async () => {
      await join(1);
      await waitFor(() => { expect(seated(shown.at(-1))).toHaveLength(2); });
      const row = within(screen.getByTestId("floor-glance-workers")).getAllByTestId("floor-glance-row").find((each) => each.textContent.startsWith("Builder"));
      await userEvent.click(row ?? document.body);
      await screen.findByRole("dialog", { name: "Builder on item 1" });
      const left = { ...moment("06:40", "agent-ended", "w1ex"), role: "builder" };
      act(() => { for (const listener of heard) listener({ type: "timeline", projectId: "p1", shiftId: SHIFT.id, event: left }); });
      await waitFor(() => { expect(screen.queryByText(/^Builder · Item 1/)).toBeNull(); });
      expect(screen.getByRole("dialog", { name: "Builder on item 1" })).toBeInTheDocument();
    });

    it("stops the replay when a person goes back to the newest moment", async () => {
      await join(1);
      await userEvent.click(screen.getByRole("button", { name: "Play" }));
      expect(screen.getByRole("button", { name: "Pause" })).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Follow live" }));
      expect(screen.getByRole("button", { name: "Play" })).toBeInTheDocument();
    });

    it("leaves the desk of the shift's own agent empty when that one is gone", async () => {
      await join(0, { gone: "crashed" });
      expect(shown.flatMap(seated).filter(({ coordinates }) => coordinates)).toEqual([]);
    });
  });

  it("can follow the action without changing the selected moment", async () => {
    start();
    const button = await screen.findByRole("button", { name: "Follow action" });
    const before = shown.at(-1);
    await userEvent.click(button);
    expect(direct).toHaveBeenLastCalledWith(true);
    expect(button).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(button);
    expect(direct).toHaveBeenLastCalledWith(false);
    expect(shown.at(-1)).toEqual(before);
  });

  it("holds still for a person who chose less motion in the app", async () => {
    const answer = globalThis.fetch;
    vi.stubGlobal("fetch", (...asked: Parameters<typeof fetch>) => (asked[0] === "/api/settings" ? Promise.resolve(json({ settings: { motion: "reduced" }, hasOwnBackground: false })) : answer(...asked)));
    start();
    expect(await screen.findAllByTestId("floor-moment")).toHaveLength(5);
    await waitFor(() => { expect(screen.queryByRole("button", { name: "Follow action" })).toBeNull(); });
  });

  it("lists the shift's moments, and shows the floor as it stood at the one clicked", async () => {
    start();
    expect(await screen.findAllByTestId("floor-moment")).toHaveLength(5);
    await userEvent.click(screen.getAllByTestId("floor-moment")[2] ?? document.body);
    await waitFor(() => { expect(shown.at(-1)?.paused).toBe(true); });
    expect(screen.getByText("Waiting out a usage limit")).toBeInTheDocument();
  });

  describe("with records of reviews, votes and allowances", () => {
    const open = async (reduced = false) => {
      if (reduced) vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduced-motion"), media: query, addEventListener: () => undefined, removeEventListener: () => undefined, addListener: () => undefined, removeListener: () => undefined }));
      stubFetch(({ url }) => {
        if (url.endsWith("/timeline")) return json(TOLD_TIMELINE);
        if (url.endsWith("/decisions")) return json({ decisions: [] });
        if (url === "/api/projects") return json({ listPath: "/x", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
        return json({ ...SHIFT, items: TOLD_ITEMS, receipts: [] });
      });
      const catalog = start();
      await screen.findAllByTestId("floor-moment");
      await waitFor(() => { expect(catalog.list().map((entry) => entry.key)).toContain("floor.seek"); });
      return async (time: string): Promise<string> => {
        await catalog.execute({ key: "floor.seek", args: { to: new Date(toldAt(time)).toISOString() }, idempotencyKey: time });
        return (await screen.findByTestId("floor-scenes")).textContent;
      };
    };

    it.each([false, true])("says in words what the scenes show at each moment (less motion: %s)", async (reduced) => {
      const read = await open(reduced);
      expect(await read("20:14")).toContain("The Reviewer found something serious.");
      const sealed = await read("20:32");
      expect(sealed).toContain("Judge 1 has not voted.");
      expect(sealed).not.toContain("wins");
      expect(await read("20:38")).toContain("Judge 2 votes for candidate 1.");
      const decided = await read("20:41");
      expect(decided).toContain("Candidate 2 wins.");
      expect(decided).toContain("Waiting at the limit: Builder on item 3.");
      expect(await read("20:56")).not.toContain("Waiting at the limit");
    });
  });

  it("says why the shift was paused and has nobody at work meanwhile, in the scene and in the list", async () => {
    const pause = { from: "2026-11-18T07:40:00+04:00", to: "2026-11-18T08:10:00+04:00", why: "owner", said: "Back after lunch" };
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) return json(TIMELINE);
      if (url.endsWith("/decisions")) return json({ decisions: [] });
      if (url === "/api/projects") return json({ listPath: "/x", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      return json({ ...SHIFT, history: { startedAt: null, finishedAt: null, elapsedSeconds: null, pausedSeconds: null, pauses: [pause] } });
    });
    start();
    const line = (word: string) => screen.getAllByTestId("floor-moment").find((each) => each.textContent.startsWith(word));
    await screen.findAllByTestId("floor-moment");
    await userEvent.click(line("Paused") ?? document.body);
    expect(await screen.findByTestId("floor-pause")).toHaveTextContent("“Back after lunch”");
    expect(shown.at(-1)).toMatchObject({ paused: true });
    expect(shown.at(-1)?.actors.every(({ asleep }) => asleep)).toBe(true);
    expect(screen.queryByTestId("floor-glance-workers")).not.toBeInTheDocument();
    await userEvent.click(line("Work went on") ?? document.body);
    expect(shown.at(-1)).toMatchObject({ paused: false });
    expect(screen.queryByTestId("floor-pause")).not.toBeInTheDocument();
  });

  it("has nobody at work and every item done once the last items of a shift were closed by hand", async () => {
    const events = [moment("06:00", "start"), moment("06:00", "item-started", "w1ex"), moment("07:00", "item-finished", "w1ex"), moment("07:05", "item-started", "n2co")];
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) return json({ ...TIMELINE, events });
      if (url.endsWith("/decisions")) return json({ decisions: [] });
      if (url === "/api/projects") return json({ listPath: "/x", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      return json({ ...SHIFT, place: "live", archive: null, filedOn: null, state: "not-armed" });
    });
    start();
    await waitFor(() => { expect(shown.at(-1)?.papers.map((paper) => paper.state)).toEqual(["done", "done"]); });
    expect(shown.at(-1)?.actors.filter(({ seat }) => seat !== null)).toEqual([]);
    expect(screen.queryByTestId("floor-glance-workers")).not.toBeInTheDocument();
    await userEvent.click(screen.getAllByTestId("floor-moment")[0] ?? document.body);
    expect(shown.at(-1)?.papers.map((paper) => paper.state)).not.toContain("done");
  });

  it("says nothing of reviews' findings, votes or allowances a shift did not record", async () => {
    start();
    await screen.findAllByTestId("floor-moment");
    expect(screen.queryByTestId("floor-scenes")).not.toBeInTheDocument();
  });

  it("opens a station's item, which leads to its receipt, from the catalog, as a click on the station does", async () => {
    const catalog = start();
    await screen.findAllByTestId("floor-moment");
    await waitFor(() => { expect(catalog.list().map((entry) => entry.key)).toContain("floor.station"); });
    const receipt = await catalog.execute({ key: "floor.station", args: { itemId: "w1ex" }, idempotencyKey: "station" });
    expect(receipt.status).toBe("executed");
    const dialog = await screen.findByRole("dialog", { name: "1. Write the folder export." });
    await userEvent.click(await within(dialog).findByRole("button", { name: "Receipt" }));
    expect(await within(dialog).findByTestId("receipt-view")).toHaveTextContent("Done.");
  });

  describe("with six runs at once", () => {
    const SIX_SHIFT = {
      ...SHIFT,
      state: "armed",
      items: SIX_ITEMS,
      receipts: [{ id: "01-draw-a1aa", itemId: "a1aa", path: ".nightshift/shifts/export-notes/receipts/01-draw-a1aa.md", kind: "receipt" }],
      agents: [
        { ...SHIFT, id: "export-notes-builder-d4dd", role: "builder", parentId: SHIFT.id, itemId: "d4dd", title: "Builder on item 4" },
        { ...SHIFT, id: "export-notes-builder-e5ee", role: "builder", parentId: SHIFT.id, itemId: "e5ee", title: "Builder on item 5" },
      ],
    } satisfies ShiftDetail;
    const DECISION = {
      id: DECISION_ID,
      title: "Which folder?",
      kind: "decision",
      status: "open",
      state: "open",
      shift: "export-notes",
      item: "e5ee",
      by: "",
      computer: "",
      created: "2026-11-18 06:10 (UTC+04:00)",
      answered: "",
      answeredAt: "",
      answer: "",
      archived: false,
      notice: false,
      text: "Which folder should the export use?\n\n**Default:** the notes folder.",
      path: "inbox/decisions/which-folder-k7qm.md",
      receipt: null,
      ask: null,
      itemTitle: null,
      followUp: false,
    };

    beforeEach(() => {
      stubFetch(({ url }) => {
        if (url.endsWith("/timeline")) return json(SIX_TIMELINE);
        if (url.endsWith("/labels")) return json(NO_LABELS);
        if (url.endsWith("/decisions")) return json({ decisions: [DECISION] });
        if (url === "/api/projects") return json({ listPath: "/x", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
        if (url.endsWith("/commands")) return json({ groups: [], discrepancies: [] });
        if (url.includes("/receipts/")) return json({ id: "01-draw-a1aa", itemId: "a1aa", path: SIX_SHIFT.receipts[0]?.path, kind: "receipt", markdown: "# 1. Draw the export.\n\nDrawn." });
        return json(SIX_SHIFT);
      });
    });

    const row = async (section: string, text: string) => {
      const list = await screen.findByTestId(`floor-glance-${section}`);
      const found = within(list).getAllByTestId("floor-glance-row").find((candidate) => candidate.textContent.includes(text));
      if (found === undefined) throw new Error(`no row reading "${text}" under ${section}`);
      return found;
    };

    it("shows the floor as the last moment left it, and lists the same", async () => {
      start();
      await waitFor(() => { expect(shown.at(-1)?.actors.filter((actor) => actor.seat !== null)).toHaveLength(4); });
      const workers = within(await screen.findByTestId("floor-glance-workers")).getAllByTestId("floor-glance-row");
      const names = workers.map((entry) => entry.textContent.split(" · ").slice(0, 2).join(" · "));
      expect(names.toSorted()).toEqual(["Builder · Item 4", "Builder · Item 5", "Builder · Item 6", "Coordinator · Item 7"]);
      expect(within(screen.getByTestId("floor-glance-decisions")).getByText(/Which folder\?/)).toBeInTheDocument();
      expect(within(screen.getByTestId("floor-glance-retried")).getByText(/Item 4 · try 2/)).toBeInTheDocument();
      expect(within(screen.getByTestId("floor-glance-finished")).getAllByTestId("floor-glance-row")).toHaveLength(3);
    });

    it("opens an item and its receipt, an agent's page and a waiting decision from the lists", async () => {
      start();
      await userEvent.click(await row("finished", "Item 1"));
      const receipt = await screen.findByRole("dialog", { name: "1. Draw the export." });
      await userEvent.click(await within(receipt).findByRole("button", { name: "Receipt" }));
      expect(await within(receipt).findByTestId("receipt-view")).toHaveTextContent("Drawn.");
      await userEvent.keyboard("{Escape}");
      await waitFor(() => { expect(screen.queryByRole("dialog", { name: "1. Draw the export." })).not.toBeInTheDocument(); });

      await userEvent.click(await row("workers", "Item 4"));
      const builder = await screen.findByRole("dialog", { name: "Builder on item 4" });
      expect(within(builder).getByRole("link", { name: "Open this agent's page" })).toHaveAttribute("href", expect.stringContaining("export-notes-builder-d4dd"));
      await userEvent.keyboard("{Escape}");
      await waitFor(() => { expect(screen.queryByRole("dialog", { name: "Builder on item 4" })).not.toBeInTheDocument(); });

      await userEvent.click(await row("decisions", "Which folder?"));
      // The dialog's heading is short; the question leads its body.
      const decision = await screen.findByRole("dialog", { name: /^Decision/ });
      expect(within(decision).getByTestId("decision-view")).toHaveTextContent("Which folder?");
      expect(within(decision).getByText(/Which folder should the export use\?/)).toBeInTheDocument();
    });

    it("says plainly when the records hold no page for an agent", async () => {
      start();
      await userEvent.click(await row("workers", "Item 6"));
      const builder = await screen.findByRole("dialog", { name: "Builder on item 6" });
      expect(within(builder).getByText("The records hold no page for this agent yet.")).toBeInTheDocument();
    });

    it("says that a shift no longer at work took no messages, in its Coordinator's dialog", async () => {
      start();
      await userEvent.click(await row("workers", "Coordinator"));
      const coordinator = await screen.findByRole("dialog", { name: "Coordinator" });
      expect(within(coordinator).getByText(/No messages were sent to this shift/)).toBeInTheDocument();
    });
  });
});
