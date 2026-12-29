import type { ShiftItem } from "@contracts/shifts";
import type { TimelineEvent, TimelineKind } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { glanceOf } from "./glance";
import { breaksOf, floorAt, spanOf, type FloorState, withLive } from "./replay";
import { DECISION_ID, SIX_EVENTS, SIX_ITEMS, SIX_ORDER, sixAt } from "./six-shifts.fixture";

const ITEMS: ShiftItem[] = [
  { number: 1, id: "w1ex", title: "Write the folder export.", state: "ticked", closing: null, ownerMarked: false, receiptId: "01-write", criteria: [], builder: null },
  { number: 2, id: "n2co", title: "Keep the column heading.", state: "ticked", closing: null, ownerMarked: false, receiptId: "02-keep", criteria: [], builder: null },
  { number: 3, id: "s3op", title: "Stop here.", state: "stopped", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
];

const at = (time: string, kind: TimelineKind, itemId: string | null = null, decisionId: string | null = null): TimelineEvent => ({
  id: `${kind}:${itemId ?? ""}:${time}`,
  kind,
  at: `2026-11-18T${time}:00+04:00`,
  itemId,
  decisionId,
  title: null,
  role: kind === "agent-joined" || kind === "agent-ended" ? "builder" : null,
  number: null,
  failed: false, left: null, said: null,
});

/** The fixture shift: an agent, a usage limit, a revival and a parked decision. */
const EVENTS: TimelineEvent[] = [
  at("06:00", "start"),
  at("06:00", "item-started", "w1ex"),
  at("07:00", "item-finished", "w1ex"),
  at("07:05", "decision-parked", "n2co", "k7qm"),
  at("07:10", "item-started", "n2co"),
  at("07:10", "usage-limit"),
  at("07:12", "agent-joined", "n2co"),
  at("07:30", "revival", "n2co"),
  at("08:05", "agent-ended", "n2co"),
  at("08:15", "item-finished", "n2co"),
  at("08:20", "decision-answered", "n2co", "k7qm"),
  at("08:30", "clock-out"),
];

const moment = (time: string) => Date.parse(`2026-11-18T${time}:00+04:00`);
const station = (state: FloorState, itemId: string) => state.stations.find((candidate) => candidate.itemId === itemId);

describe("replaying a shift on the floor", () => {
  it("puts a moment that is told late at its own time, and one it has already in once", () => {
    const read = [at("02:10", "start"), at("02:12", "agent-joined", "a1aa")];
    const crashed = at("02:11", "agent-ended", "b2bb");
    expect(withLive(read, [crashed, at("02:12", "agent-joined", "a1aa")]).map((event) => event.id)).toEqual([read[0]?.id, crashed.id, read[1]?.id]);
  });

  it("covers the shift from its first moment to its last", () => {
    expect(spanOf(EVENTS.map((event) => Date.parse(event.at)))).toEqual({ from: moment("06:00"), to: moment("08:30") });
    expect(spanOf([])).toBeNull();
  });

  it("shows the coordinator at the first station while it works", () => {
    const state = floorAt(ITEMS, EVENTS, moment("06:30"));
    expect(station(state, "w1ex")?.state).toBe("working");
    expect(station(state, "n2co")?.state).toBe("waiting");
    expect(state.workers).toEqual([{ id: "coordinator", role: "coordinator", number: null, itemId: "w1ex", state: "working" }]);
  });

  it("lights a parked decision, pauses at a usage limit, and brings a helper in", () => {
    const state = floorAt(ITEMS, EVENTS, moment("07:20"));
    expect(station(state, "w1ex")?.state).toBe("done");
    expect(station(state, "n2co")).toMatchObject({ state: "working", decisionIds: ["k7qm"] });
    expect(state.paused).toBe(true);
    expect(state.workers).toEqual(
      expect.arrayContaining([
        { id: "coordinator", role: "coordinator", number: null, itemId: "n2co", state: "paused" },
        { id: "builder-n2co", role: "builder", number: null, itemId: "n2co", state: "working" },
      ]),
    );
  });

  it("works again once the shift is started by hand after a usage limit", () => {
    const events = [at("06:00", "start"), at("06:00", "item-started", "w1ex"), at("07:00", "usage-limit"), at("08:00", "start"), at("08:05", "item-started", "w1ex")];
    expect(floorAt(ITEMS, events, moment("07:30")).paused).toBe(true);
    const started = floorAt(ITEMS, events, moment("08:10"));
    expect(started.paused).toBe(false);
    expect(started.workers).toEqual([{ id: "coordinator", role: "coordinator", number: null, itemId: "w1ex", state: "working" }]);
  });

  it("comes back at the revival, lets the helper go, and clears the answered decision", () => {
    const revived = floorAt(ITEMS, EVENTS, moment("07:40"));
    expect(revived.paused).toBe(false);
    expect(revived.workers.find((worker) => worker.id === "coordinator")?.state).toBe("working");
    const later = floorAt(ITEMS, EVENTS, moment("08:25"));
    expect(later.workers.map((worker) => worker.id)).toEqual(["coordinator"]);
    expect(station(later, "n2co")).toMatchObject({ state: "done", decisionIds: [] });
  });

  it("lists nobody at work once the shift has clocked out, even an agent whose end was never recorded", () => {
    const events = [at("06:00", "start"), at("06:05", "agent-joined", "w1ex"), at("08:30", "clock-out")];
    const workersAt = (time: string) => glanceOf(floorAt(ITEMS, events, moment(time))).workers.map((worker) => worker.id);
    expect(workersAt("06:10")).toContain("builder-w1ex");
    expect(workersAt("08:30")).toEqual([]);
  });

  it("ends at clock-out, and shows a stopped item as stopped once the shift is over", () => {
    const end = floorAt(ITEMS, EVENTS, moment("08:30"));
    expect(end.ended).toBe(true);
    expect(end.workers).toEqual([{ id: "coordinator", role: "coordinator", number: null, itemId: null, state: "away" }]);
    expect(station(end, "s3op")).toMatchObject({ state: "stopped", failed: true });
    expect(station(floorAt(ITEMS, EVENTS, moment("08:00")), "s3op")?.state).toBe("waiting");
    expect(end.last?.kind).toBe("clock-out");
  });

  it("stands in a pause from when it began until work went on, whatever else is recorded of it", () => {
    const pauses = breaksOf({ pauses: [{ from: "2026-11-18T07:00:00+04:00", to: "2026-11-18T07:15:00+04:00", why: "quiet", said: null }, { from: "2026-11-18T08:30:00+04:00", to: null, why: "owner", said: "Enough for today" }] });
    const pauseAt = (time: string) => floorAt(ITEMS, EVENTS, moment(time), {}, { pauses }).pause;
    expect(["06:59", "07:00", "07:14", "07:15", "08:29"].map((time) => pauseAt(time)?.why ?? null)).toEqual([null, "quiet", "quiet", null, null]);
    expect(pauseAt("08:30")).toMatchObject({ why: "owner", said: "Enough for today" });
  });

  it("counts as handed back what a Reviewer's verdict asked to change, and not an approval", () => {
    const steps = [{ kind: "changesRequested", at: moment("07:05") }, { kind: "approved", at: moment("07:10") }] as const;
    const returns = (time: string, of: readonly (typeof steps)[number][]) => station(floorAt(ITEMS, EVENTS, moment(time), {}, { reviews: new Map([["n2co", of]]) }), "n2co")?.returns;
    expect([returns("07:04", steps), returns("07:05", steps), returns("07:20", steps), returns("08:25", [steps[1]])]).toEqual([0, 1, 1, 0]);
  });

  it("works again once a shift that clocked out is brought back", () => {
    const events = [...EVENTS, at("20:47", "revival"), at("20:47", "item-started", "s3op")];
    const resumed = floorAt(ITEMS, events, moment("20:47"));
    expect(resumed.ended).toBe(false);
    expect(resumed.workers).toEqual([{ id: "coordinator", role: "coordinator", number: null, itemId: "s3op", state: "working" }]);
    expect(floorAt(ITEMS, events, moment("09:00")).ended).toBe(true);
  });

  it("shows an item stopped as it stops, and starting it again as its next try", () => {
    const events = [at("06:00", "item-started", "w1ex"), at("06:30", "item-stopped", "w1ex"), at("06:40", "item-started", "w1ex")];
    expect(station(floorAt(ITEMS, events, moment("06:30")), "w1ex")).toMatchObject({ state: "stopped", failed: true, tries: 1 });
    expect(station(floorAt(ITEMS, events, moment("06:40")), "w1ex")).toMatchObject({ state: "working", failed: false, tries: 2 });
  });
});

/**
 * Each station as one short word: its state, then `!` while it has failed, `#n` from its second try,
 * `^n` once a reviewer handed it back, and `?` while a decision waits there.
 */
const codeOf = (state: FloorState) =>
  Object.fromEntries(
    state.stations.map((s) => [
      s.itemId,
      `${s.state}${s.failed ? "!" : ""}${s.tries > 1 ? `#${String(s.tries)}` : ""}${s.returns > 0 ? `^${String(s.returns)}` : ""}${s.decisionIds.length > 0 ? "?" : ""}`,
    ]),
  );

const WAITING = { b2bb: "waiting", c3cc: "waiting", d4dd: "waiting", e5ee: "waiting", f6ff: "waiting" };

/** The timeline read by hand: who is on the floor and how every station stands after each moment. */
const EXPECTED: readonly { readonly time: string; readonly workers: readonly string[]; readonly stations: Record<string, string> }[] = [
  { time: "06:00", workers: ["coordinator"], stations: { a1aa: "working", ...WAITING, g7gg: "blocked" } },
  {
    time: "06:01",
    workers: ["coordinator", "builder-b2bb", "builder-c3cc"],
    stations: { a1aa: "working", ...WAITING, b2bb: "working", c3cc: "working", g7gg: "blocked" },
  },
  {
    time: "06:02",
    workers: ["coordinator", "builder-b2bb", "builder-c3cc", "builder-d4dd", "builder-e5ee"],
    stations: { a1aa: "working", b2bb: "working", c3cc: "working", d4dd: "working", e5ee: "working", f6ff: "waiting", g7gg: "blocked" },
  },
  {
    time: "06:03",
    workers: ["coordinator", "builder-b2bb", "builder-c3cc", "builder-d4dd", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "working", b2bb: "working", c3cc: "working", d4dd: "working", e5ee: "working", f6ff: "working", g7gg: "blocked" },
  },
  {
    time: "06:10",
    workers: ["coordinator", "builder-b2bb", "builder-c3cc", "builder-d4dd", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "working", b2bb: "working", c3cc: "working", d4dd: "working", e5ee: "working?", f6ff: "working", g7gg: "blocked" },
  },
  {
    time: "06:20",
    workers: ["coordinator", "builder-b2bb", "builder-c3cc", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "working", b2bb: "working", c3cc: "working", d4dd: "working!", e5ee: "working?", f6ff: "working", g7gg: "blocked" },
  },
  {
    time: "06:25",
    workers: ["coordinator", "builder-b2bb", "builder-c3cc", "builder-d4dd", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "working", b2bb: "working", c3cc: "working", d4dd: "working#2", e5ee: "working?", f6ff: "working", g7gg: "blocked" },
  },
  {
    time: "06:30",
    workers: ["coordinator", "builder-c3cc", "builder-d4dd", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "working", b2bb: "working", c3cc: "working", d4dd: "working#2", e5ee: "working?", f6ff: "working", g7gg: "blocked" },
  },
  {
    time: "06:31",
    workers: ["coordinator", "builder-c3cc", "builder-d4dd", "builder-e5ee", "builder-f6ff", "reviewer-b2bb"],
    stations: { a1aa: "working", b2bb: "review", c3cc: "working", d4dd: "working#2", e5ee: "working?", f6ff: "working", g7gg: "blocked" },
  },
  {
    time: "06:40",
    workers: ["coordinator", "builder-c3cc", "builder-d4dd", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "working", b2bb: "working^1", c3cc: "working", d4dd: "working#2", e5ee: "working?", f6ff: "working", g7gg: "blocked" },
  },
  {
    time: "06:45",
    workers: ["coordinator", "builder-c3cc", "builder-d4dd", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "working", b2bb: "done^1", c3cc: "working", d4dd: "working#2", e5ee: "working?", f6ff: "working", g7gg: "blocked" },
  },
  {
    time: "06:50",
    workers: ["coordinator", "builder-c3cc", "builder-d4dd", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "done", b2bb: "done^1", c3cc: "working", d4dd: "working#2", e5ee: "working?", f6ff: "working", g7gg: "waiting" },
  },
  {
    time: "06:55",
    workers: ["coordinator", "builder-d4dd", "builder-c3cc", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "done", b2bb: "done^1", c3cc: "working", d4dd: "working#2", e5ee: "working?", f6ff: "working", g7gg: "working" },
  },
  {
    time: "07:00",
    workers: ["coordinator", "builder-d4dd", "builder-e5ee", "builder-f6ff"],
    stations: { a1aa: "done", b2bb: "done^1", c3cc: "done", d4dd: "working#2", e5ee: "working?", f6ff: "working", g7gg: "working" },
  },
];

describe("six runs at once on the floor", () => {
  const shownAt = (time: string) => floorAt(SIX_ITEMS, SIX_EVENTS, Date.parse(sixAt(time)), SIX_ORDER);

  it("reads every moment of the timeline, and no moment is left unchecked", () => {
    const times = [...new Set(SIX_EVENTS.map((event) => event.at))];
    expect(EXPECTED.map((row) => sixAt(row.time))).toEqual(times);
  });

  it.each(EXPECTED)("stands at $time as the timeline says", ({ time, workers, stations }) => {
    const state = shownAt(time);
    expect(state.workers.map((worker) => worker.id).toSorted()).toEqual([...workers].toSorted());
    expect(codeOf(state)).toEqual(stations);
    expect(state.last?.at).toBe(sixAt(time));
  });

  it("puts the coordinator where it last started, and every helper at its own item", () => {
    expect(shownAt("06:03").workers.map((worker) => [worker.id, worker.itemId])).toEqual([
      ["coordinator", "a1aa"],
      ["builder-b2bb", "b2bb"],
      ["builder-c3cc", "c3cc"],
      ["builder-d4dd", "d4dd"],
      ["builder-e5ee", "e5ee"],
      ["builder-f6ff", "f6ff"],
    ]);
    expect(shownAt("06:55").workers.find((worker) => worker.id === "coordinator")?.itemId).toBe("g7gg");
  });

  it("lists, at a glance, the six at work, what waits on what, the return, the failure, the retry and the waiting decision", () => {
    const busy = glanceOf(shownAt("06:10"));
    expect(busy.workers).toHaveLength(6);
    expect(busy.active).toHaveLength(6);
    expect(busy.blocked.map((s) => [s.itemId, s.waitingOn])).toEqual([["g7gg", ["a1aa", "b2bb"]]]);
    expect(busy.decisions).toEqual([{ decisionId: DECISION_ID, itemId: "e5ee" }]);
    expect(glanceOf(shownAt("06:20")).failed.map((s) => s.itemId)).toEqual(["d4dd"]);
    expect(glanceOf(shownAt("06:31")).review.map((s) => s.itemId)).toEqual(["b2bb"]);
    const later = glanceOf(shownAt("06:40"));
    expect(later.returned.map((s) => s.itemId)).toEqual(["b2bb"]);
    expect(later.retried.map((s) => [s.itemId, s.tries])).toEqual([["d4dd", 2]]);
    expect(later.failed).toEqual([]);
    expect(glanceOf(shownAt("07:00")).finished.map((s) => s.itemId)).toEqual(["a1aa", "b2bb", "c3cc"]);
  });

  it("says when the records last spoke of each station, and nothing for one they never named", () => {
    const state = shownAt("06:40");
    expect(station(state, "d4dd")?.since).toBe(sixAt("06:25"));
    expect(station(state, "g7gg")?.since).toBeNull();
  });
});
