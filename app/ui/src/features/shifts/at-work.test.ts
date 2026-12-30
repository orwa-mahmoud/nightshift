import type { ShiftItem } from "@contracts/shifts";
import { ITEM_STATES, SHIFT_STATES } from "@contracts/shifts";
import type { TimelineEvent, TimelineHelper, TimelineKind, TimelineResponse } from "@contracts/timeline";
import { HELPER_ENDS, LEAVE_REASONS, TIMELINE_KINDS } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { atWork, byRole, hasContext } from "./at-work";
import { glanceOf } from "./floor/glance";
import { floorAt } from "./floor/replay";
import { nightOf } from "./night";

const ITEMS: readonly ShiftItem[] = ["aa11", "bb22"].map((id, index) => ({ number: index + 1, id, title: id, state: ITEM_STATES.open, closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null }));

let minute = 0;
const moment = (kind: TimelineKind, itemId: string | null = null, role: TimelineEvent["role"] = null, number: number | null = null): TimelineEvent => {
  minute += 1;
  return { id: `m${String(minute)}`, kind, at: new Date(Date.UTC(2026, 11, 20, 1, minute)).toISOString(), itemId, decisionId: null, title: null, role, number, failed: false, left: null, said: null };
};
const { agentEnded: ended, agentJoined: joined, start, itemStarted, itemFinished, clockOut, usageLimit, revival } = TIMELINE_KINDS;

const timelineOf = (events: readonly TimelineEvent[]): TimelineResponse => ({ projectId: "p1", shiftId: "night", events: [...events], decisions: { parked: 0, answered: 0 }, after: {}, seats: [], records: [] });
const working = (events: readonly TimelineEvent[]) => atWork({ state: SHIFT_STATES.armed }, ITEMS, timelineOf(events)).agents;
const counts = (events: readonly TimelineEvent[]) => byRole(working(events)).map(({ role, count }) => `${String(count)} ${role}`);
const on = (events: readonly TimelineEvent[], itemId: string) => working(events).filter((agent) => agent.itemId === itemId).map((agent) => agent.id);

describe("who works on a shift now", () => {
  it("is the Coordinator alone, once, also while it builds an item itself", () => {
    expect(counts([])).toEqual(["1 coordinator"]);
    const solo = [moment(start), moment(itemStarted, "aa11")];
    expect(counts(solo)).toEqual(["1 coordinator"]);
    expect(on(solo, "aa11")).toEqual(["coordinator"]);
    expect(on([...solo, moment(itemFinished, "aa11")], "aa11")).toEqual([]);
  });

  it("does not give the Coordinator an item whose Builder left before anyone took it up", () => {
    const left: TimelineEvent = { ...moment(ended, "aa11", "builder"), left: LEAVE_REASONS.signedOut };
    const events = [moment(start), moment(joined, "aa11", "builder"), moment(itemStarted, "aa11"), { ...left, id: "left", at: new Date(Date.UTC(2026, 11, 20, 3)).toISOString() }];
    expect(on(events, "aa11")).toEqual([]);
    expect(counts(events)).toEqual(["1 coordinator"]);
  });

  it("follows a competition from its Builders to its Judges, with a Reviewer at work on another item", () => {
    const events = [moment(start), moment(joined, "aa11", "builder", 1), moment(joined, "aa11", "builder", 2), moment(joined, "bb22", "reviewer")];
    expect(counts(events)).toEqual(["1 coordinator", "2 builder", "1 reviewer"]);
    events.push(moment(ended, "aa11", "builder", 1));
    expect(on(events, "aa11")).toEqual(["builder2-aa11"]);
    events.push(moment(ended, "aa11", "builder", 2), moment(joined, "aa11", "judge", 1), moment(joined, "aa11", "judge", 2));
    expect(counts(events)).toEqual(["1 coordinator", "1 reviewer", "2 judge"]);
    // A retry of a candidate that is at work again is the same agent, not a third.
    events.push(moment(joined, "aa11", "builder", 1), moment(joined, "aa11", "builder", 1));
    expect(counts(events)).toEqual(["1 coordinator", "1 builder", "1 reviewer", "2 judge"]);
  });

  it("counts an agent that was only noticed, at its item or at none, and gives the item back once it has gone", () => {
    const helper = (id: string, itemId: string | null, to: number | null): TimelineHelper => ({ id, from: 1_797_728_400, to, ended: to === null ? null : HELPER_ENDS.unknown, itemId, host: "codex", model: null, name: null, task: "Look", subagent: false, tokens: null });
    const events = [moment(start), moment(itemStarted, "aa11")];
    const shown = (helpers: readonly TimelineHelper[]) => atWork({ state: SHIFT_STATES.armed }, ITEMS, nightOf({ ...timelineOf(events), helpers }));
    const both = shown([helper("h1", "bb22", null), helper("h2", null, null)]);
    expect(byRole(both.agents).map(({ role, count }) => `${String(count)} ${role}`)).toEqual(["1 coordinator", "2 helper"]);
    expect(both.agents.map(({ itemId }) => itemId)).toEqual(["aa11", "bb22", null]);
    // One that helps with the Coordinator's own item does not take the item from it.
    expect(shown([helper("h1", "aa11", null)]).agents.map(({ role, itemId }) => [role, itemId])).toEqual([["coordinator", "aa11"], ["helper", "aa11"]]);
    expect(shown([helper("h1", "bb22", 1_797_728_460)]).agents.map(({ itemId }) => itemId)).toEqual(["aa11"]);
    const floor = floorAt(ITEMS, nightOf({ ...timelineOf(events), helpers: [helper("h1", "bb22", 1_797_728_460)] }).events, Number.MAX_SAFE_INTEGER);
    expect(floor.stations.map(({ state }) => state)).toEqual(["working", "waiting"]);
  });

  it("counts nobody on a shift that is paused, and the one who came back after a resume", () => {
    const events = [moment(start), moment(joined, "aa11", "builder"), moment(clockOut)];
    expect(atWork({ state: SHIFT_STATES.stopped }, ITEMS, timelineOf(events)).agents).toEqual([]);
    expect(counts([...events, moment(ended, "aa11", "builder"), moment(start)])).toEqual(["1 coordinator"]);
  });

  it("leaves out a Coordinator that waits out a usage limit, until it is brought back", () => {
    const events = [moment(start), moment(usageLimit)];
    expect(atWork({ state: SHIFT_STATES.armed }, ITEMS, timelineOf(events))).toMatchObject({ agents: [], waits: true });
    expect(counts([...events, moment(revival)])).toEqual(["1 coordinator"]);
  });

  it("leaves out a Coordinator that is gone, with the item it worked, and keeps the agents that go on", () => {
    const events = [moment(start), moment(itemStarted, "aa11"), moment(joined, "bb22", "builder")];
    const work = atWork({ state: SHIFT_STATES.armed, gone: LEAVE_REASONS.crashed }, ITEMS, timelineOf(events));
    expect([work.agents.map((agent) => agent.role), [...work.dropped]]).toEqual([["builder"], ["aa11"]]);
  });

  it("leaves out a Coordinator whose work stopped while its session stays open", () => {
    const events = [moment(start), moment(itemStarted, "aa11")];
    expect(atWork({ state: SHIFT_STATES.armed, idleSince: "2026-12-23T06:26:00.000Z" }, ITEMS, timelineOf(events)).agents).toEqual([]);
  });

  it("puts every agent at the item the floor puts it at, moment by moment", () => {
    const events = [moment(start), moment(itemStarted, "bb22"), moment(joined, "aa11", "builder"), moment(ended, "aa11", "builder"), moment(joined, "aa11", "reviewer"), moment(joined, "bb22", "builder")];
    events.forEach((_, index) => {
      const past = events.slice(0, index + 1);
      const floor = glanceOf(floorAt(ITEMS, past, Number.MAX_SAFE_INTEGER)).workers;
      expect(working(past).map(({ id, itemId }) => [id, itemId])).toEqual(floor.map(({ id, itemId }) => [id, itemId]));
    });
  });

  it("has a context to open only while an agent works", () => {
    const states = Object.values(SHIFT_STATES).filter((state) => hasContext({ state }));
    expect(states).toEqual([SHIFT_STATES.armed]);
    expect(hasContext({ state: SHIFT_STATES.armed, gone: LEAVE_REASONS.crashed })).toBe(false);
  });
});
