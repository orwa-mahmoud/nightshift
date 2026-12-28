import type { ShiftDetail } from "@contracts/shifts";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithProviders } from "../../../../test/render";
import { stubFetch } from "../../../../test/fetch-stub";
import type { Stage } from "./stage";
import { SUBAGENT_ITEMS, SUBAGENT_TIMELINE } from "./subagents.fixture";

const shown: Stage[] = [];

// jsdom has no WebGL: the scene is replaced by one that records what the page asks it to show.
vi.mock("./floor-scene", () => ({
  FloorScene: class {
    readonly busy = false;
    pace = 1;
    readonly build = vi.fn();
    show(stage: Stage): void {
      shown.push(stage);
    }
    readonly follow = vi.fn();
    readonly repaint = vi.fn();
    readonly direct = vi.fn();
    readonly setTime = vi.fn();
    readonly dispose = vi.fn();
  },
}));

const { FloorPage } = await import("./FloorPage");

const SHIFT = {
  id: SUBAGENT_TIMELINE.shiftId,
  place: "filed",
  archive: "2026-12-18",
  filedOn: "2026-12-18",
  role: "coordinator",
  number: null,
  parentId: null,
  itemId: null,
  state: "ended",
  title: "Sort the notes",
  open: 3,
  ticked: 1,
  stopped: 0,
  closed: 0,
  openItemId: null,
  tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 0, reasoning: 0 },
  models: [],
  time: { workingSeconds: 0, pausedSeconds: 0 }, itemTitles: [], pause: null, leaves: null, carried: [],
  items: SUBAGENT_ITEMS,
  receipts: [],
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

const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });
const SUBAGENT = /\(subagent\)/;
const TAKEN = /ran out of usage on item (\d)\. .+ \(subagent\)( · \d)? took it over\./;

describe("Builders that move into the coordinator's own session", () => {
  beforeEach(() => {
    shown.length = 0;
    stubFetch(({ url }) => {
      if (url.endsWith("/timeline")) return json(SUBAGENT_TIMELINE);
      if (url.endsWith("/decisions")) return json({ decisions: [] });
      if (url === "/api/projects") return json({ listPath: "/x", projects: [{ id: "p1", name: "harbor", path: "/work/harbor", state: "ready" }] });
      if (url.endsWith("/commands")) return json({ groups: [], discrepancies: [] });
      return json(SHIFT);
    });
  });

  afterEach(() => vi.unstubAllGlobals());

  const start = () => {
    const router = createMemoryRouter([{ path: "/projects/:projectId/shifts/:shiftId/floor", element: <FloorPage /> }], { initialEntries: [`/projects/p1/shifts/${SHIFT.id}/floor`] });
    renderWithProviders(<RouterProvider router={router} />);
  };

  it("shows four Builders leaving on a usage limit, the subagents that took their items over at work, and the coordinator waiting on them", async () => {
    start();
    await screen.findAllByTestId("floor-moment");
    await waitFor(() => { expect(shown.at(-1)?.departures).toHaveLength(4); });
    const stage = shown.at(-1);
    if (stage === undefined) throw new Error("the floor showed nothing");

    // Four stretcher departures, each taken over by a subagent's figure.
    expect(stage.departures.map((departure) => departure.reason)).toEqual(["out-of-usage", "out-of-usage", "out-of-usage", "out-of-usage"]);
    expect(stage.departures.every((departure) => departure.takenBy?.includes("/subagent#") === true)).toBe(true);
    expect(new Set(stage.departures.map((departure) => departure.takenBy)).size).toBe(4);

    // Three subagents at desks on their items; the one that finished is off its desk, its item done.
    const working = stage.actors.filter((actor) => actor.seat !== null && actor.papers.length > 0 && !actor.coordinates);
    expect(working.map((actor) => actor.papers)).toEqual([["b2bb"], ["c3cc"], ["d4dd"]]);
    expect(working.every((actor) => actor.figureId.includes("/subagent#"))).toBe(true);
    expect(stage.actors.some((actor) => actor.papers.includes("a1aa"))).toBe(false);
    expect(stage.papers.find((paper) => paper.itemId === "a1aa")?.state).toBe("done");
    expect(stage.papers.some((paper) => paper.failed)).toBe(false);

    // The coordinator, with nothing in hand, waits on them.
    const coordinator = stage.actors.find((actor) => actor.coordinates);
    expect(coordinator).toMatchObject({ papers: [], waits: true, asleep: false });

    // In words: the departures of the items still going, who works on what, and nothing failed.
    const departures = within(screen.getByTestId("floor-departures")).getAllByText(TAKEN);
    expect(departures.map((line) => TAKEN.exec(line.textContent)?.[1])).toEqual(["2", "3", "4"]);
    const workers = within(screen.getByTestId("floor-glance-workers"));
    expect(workers.getByText(/^Coordinator · waiting on the other agents/)).toBeInTheDocument();
    expect(workers.getAllByText(SUBAGENT)).toHaveLength(3);
    expect(screen.queryByTestId("floor-glance-failed")).toBeNull();
    expect(screen.getByTestId("floor-glance-finished")).toHaveTextContent("Item 1");
  });

  it("tells all four takeovers while item 1 is still going", async () => {
    start();
    const moments = await screen.findAllByTestId("floor-moment");
    const ended = moments.find((moment) => moment.textContent.startsWith("Agent ended · Builder · Item 1"));
    await userEvent.click(ended ?? document.body);
    await waitFor(() => {
      expect(within(screen.getByTestId("floor-departures")).getAllByText(TAKEN)).toHaveLength(4);
    });
  });
});
