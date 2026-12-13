import type { RunItem } from "@contracts/runs";
import type { TimelineEvent, TimelineKind } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { floorAt, spanOf } from "./replay";

const ITEMS: RunItem[] = [
  { number: 1, id: "w1ex", title: "Write the folder export.", state: "ticked", receiptId: "01-write", criteria: [] },
  { number: 2, id: "n2co", title: "Keep the column heading.", state: "ticked", receiptId: "02-keep", criteria: [] },
  { number: 3, id: "s3op", title: "Stop here.", state: "stopped", receiptId: null, criteria: [] },
];

const at = (time: string, kind: TimelineKind, itemId: string | null = null, decisionId: string | null = null): TimelineEvent => ({
  id: `${kind}:${itemId ?? ""}:${time}`,
  kind,
  at: `2026-11-18T${time}:00+04:00`,
  itemId,
  decisionId,
  title: null,
});

/** The fixture shift: a helper, a usage limit, a revival and a parked decision. */
const EVENTS: TimelineEvent[] = [
  at("06:00", "start"),
  at("06:00", "item-started", "w1ex"),
  at("07:00", "item-finished", "w1ex"),
  at("07:05", "decision-parked", "n2co", "k7qm"),
  at("07:10", "item-started", "n2co"),
  at("07:10", "usage-limit"),
  at("07:12", "helper-joined", "n2co"),
  at("07:30", "revival", "n2co"),
  at("08:05", "helper-ended", "n2co"),
  at("08:15", "item-finished", "n2co"),
  at("08:20", "decision-answered", "n2co", "k7qm"),
  at("08:30", "clock-out"),
];

const moment = (time: string) => Date.parse(`2026-11-18T${time}:00+04:00`);
const station = (state: ReturnType<typeof floorAt>, itemId: string) => state.stations.find((candidate) => candidate.itemId === itemId);

describe("replaying a shift on the floor", () => {
  it("covers the shift from its first moment to its last", () => {
    expect(spanOf(EVENTS)).toEqual({ from: moment("06:00"), to: moment("08:30") });
    expect(spanOf([])).toBeNull();
  });

  it("shows the coordinator at the first station while it works", () => {
    const state = floorAt(ITEMS, EVENTS, moment("06:30"));
    expect(station(state, "w1ex")?.state).toBe("working");
    expect(station(state, "n2co")?.state).toBe("waiting");
    expect(state.workers).toEqual([{ id: "coordinator", role: "coordinator", itemId: "w1ex", state: "working" }]);
  });

  it("lights a parked decision, pauses at a usage limit, and brings a helper in", () => {
    const state = floorAt(ITEMS, EVENTS, moment("07:20"));
    expect(station(state, "w1ex")?.state).toBe("done");
    expect(station(state, "n2co")).toMatchObject({ state: "working", decisionId: "k7qm" });
    expect(state.paused).toBe(true);
    expect(state.workers).toEqual(
      expect.arrayContaining([
        { id: "coordinator", role: "coordinator", itemId: "n2co", state: "paused" },
        { id: "helper-n2co", role: "helper", itemId: "n2co", state: "working" },
      ]),
    );
  });

  it("comes back at the revival, lets the helper go, and clears the answered decision", () => {
    const revived = floorAt(ITEMS, EVENTS, moment("07:40"));
    expect(revived.paused).toBe(false);
    expect(revived.workers.find((worker) => worker.id === "coordinator")?.state).toBe("working");
    const later = floorAt(ITEMS, EVENTS, moment("08:25"));
    expect(later.workers.map((worker) => worker.id)).toEqual(["coordinator"]);
    expect(station(later, "n2co")).toMatchObject({ state: "done", decisionId: null });
  });

  it("ends at clock-out, and shows a stopped item as stopped once the shift is over", () => {
    const end = floorAt(ITEMS, EVENTS, moment("08:30"));
    expect(end.ended).toBe(true);
    expect(end.workers).toEqual([{ id: "coordinator", role: "coordinator", itemId: null, state: "away" }]);
    expect(station(end, "s3op")?.state).toBe("stopped");
    expect(station(floorAt(ITEMS, EVENTS, moment("08:00")), "s3op")?.state).toBe("waiting");
    expect(end.last?.kind).toBe("clock-out");
  });
});
