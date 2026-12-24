import type { TimelineEvent, TimelineKind } from "@contracts/timeline";
import { AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import { LEAVE_REASONS, TIMELINE_KINDS } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { emptyShift } from "../../../test/shift";
import { byStanding, countedTo, momentsOfAgent, paceOf, paceOfAgent } from "./shift-insights";

const at = (minute: number) => `2026-12-06T04:${String(minute).padStart(2, "0")}:00+04:00`;
const event = (kind: TimelineKind, minute: number, itemId: string | null = null): TimelineEvent => ({ id: `${kind}-${String(minute)}-${itemId ?? ""}`, kind, at: at(minute), itemId, decisionId: null, title: null, role: null, number: null, failed: false, left: null, said: null });

describe("a shift's pace", () => {
  it("reads how long the night took, how long its items would have taken one after another, and the most at once", () => {
    const pace = paceOf([
      event(TIMELINE_KINDS.clockOut, 40),
      event(TIMELINE_KINDS.start, 0),
      event(TIMELINE_KINDS.itemStarted, 0, "a"),
      event(TIMELINE_KINDS.agentJoined, 5, "b"),
      event(TIMELINE_KINDS.itemFinished, 20, "a"),
      event(TIMELINE_KINDS.itemStarted, 10, "c"),
      event(TIMELINE_KINDS.itemFinished, 30, "b"),
      event(TIMELINE_KINDS.itemFinished, 35, "c"),
      event(TIMELINE_KINDS.decisionParked, 12),
    ], { parked: 2, answered: 1 });
    expect(pace.tookSeconds).toBe(40 * 60);
    expect(pace.oneAfterAnotherSeconds).toBe((20 + 25 + 25) * 60);
    expect(pace.peak).toBe(3);
    expect(pace.itemSeconds.get("b")).toBe(25 * 60);
    // The counts are the records' own: an answer with no recorded time has no event to count.
    expect([pace.decisionsParked, pace.decisionsAnswered]).toEqual([2, 1]);
  });

  it("counts a resumed shift's stretches, not the gap between them, and ends at its last work, not an answer given later", () => {
    const pace = paceOf([
      event(TIMELINE_KINDS.start, 0),
      event(TIMELINE_KINDS.itemFinished, 10, "a"),
      event(TIMELINE_KINDS.clockOut, 12),
      event(TIMELINE_KINDS.decisionAnswered, 20),
      event(TIMELINE_KINDS.itemStarted, 30, "b"),
      event(TIMELINE_KINDS.itemFinished, 45, "b"),
      event(TIMELINE_KINDS.decisionAnswered, 55),
    ], { parked: 0, answered: 2 });
    // From 0 to the clock-out at 12, then from the next work at 30 to 45; the answers at 20 and 55 are the person's.
    expect(pace.tookSeconds).toBe((12 + 15) * 60);
    expect(pace.endAt).toBe(at(45));
  });

  it("starts with the shift's own work, not a question parked while its plan was written", () => {
    const pace = paceOf([
      event(TIMELINE_KINDS.decisionParked, 0, "a"),
      event(TIMELINE_KINDS.decisionAnswered, 2, "a"),
      event(TIMELINE_KINDS.start, 40),
      event(TIMELINE_KINDS.itemStarted, 40, "a"),
      event(TIMELINE_KINDS.decisionParked, 42, "a"),
      event(TIMELINE_KINDS.itemFinished, 45, "a"),
    ], { parked: 2, answered: 1 });
    expect(pace.startAt).toBe(at(40));
    expect(pace.tookSeconds).toBe(5 * 60);
  });

  it("names the items started and not yet finished, with the moment each started", () => {
    const pace = paceOf([event(TIMELINE_KINDS.itemStarted, 0, "a"), event(TIMELINE_KINDS.itemFinished, 10, "a"), event(TIMELINE_KINDS.itemStarted, 12, "b")], { parked: 0, answered: 0 });
    expect([...pace.workingSince.entries()]).toEqual([["b", at(12)]]);
  });
});

describe("the time of a shift nobody ended", () => {
  const ms = (minute: number) => Date.parse(at(minute));
  const events = [event(TIMELINE_KINDS.start, 0), event(TIMELINE_KINDS.itemStarted, 0, "a"), event(TIMELINE_KINDS.itemFinished, 10, "a"), event(TIMELINE_KINDS.itemStarted, 10, "b")];
  const none = { parked: 0, answered: 0 };

  it("runs on to now with the item in hand, though nothing was recorded since that item started", () => {
    const pace = paceOf(events, none, countedTo({ state: SHIFT_STATES.armed }, ms(50)));
    expect([pace.tookSeconds, pace.oneAfterAnotherSeconds, pace.peak]).toEqual([50 * 60, 50 * 60, 1]);
  });

  it("runs on through a usage limit, while the item in hand stops where the work did, whatever the watchman records since", () => {
    const waits = countedTo({ state: SHIFT_STATES.armed, idleSince: at(30) }, ms(50));
    const pace = paceOf([...events, event(TIMELINE_KINDS.agentJoined, 40, null)], none, waits);
    expect([pace.tookSeconds, pace.oneAfterAnotherSeconds]).toEqual([50 * 60, 30 * 60]);
  });

  it("stops with the work once whoever worked it is gone, and with the last record once it ended", () => {
    const gone = countedTo({ state: SHIFT_STATES.armed, gone: LEAVE_REASONS.crashed, idleSince: at(30) }, ms(50));
    expect(paceOf(events, none, gone).tookSeconds).toBe(30 * 60);
    expect(paceOf(events, none, countedTo({ state: SHIFT_STATES.ended }, ms(50))).tookSeconds).toBe(10 * 60);
  });

  it("does not count on after a clock-out", () => {
    expect(paceOf([...events, event(TIMELINE_KINDS.clockOut, 20)], none, countedTo({ state: SHIFT_STATES.armed }, ms(50))).tookSeconds).toBe(20 * 60);
  });
});

describe("one agent's pace", () => {
  it("is its own time, from its joining to its end each time it worked, or until now while it works", () => {
    const of = (kind: TimelineKind, minute: number, number: number) => ({ ...event(kind, minute, "b"), role: AGENT_ROLES.builder, number });
    const events = [event(TIMELINE_KINDS.start, 0), of(TIMELINE_KINDS.agentJoined, 10, 1), of(TIMELINE_KINDS.agentJoined, 11, 2), of(TIMELINE_KINDS.agentEnded, 15, 1), of(TIMELINE_KINDS.agentJoined, 20, 1), of(TIMELINE_KINDS.agentEnded, 22, 1), event(TIMELINE_KINDS.clockOut, 50)];
    const agent = (number: number) => ({ role: AGENT_ROLES.builder, number, itemId: "b", time: { workingSeconds: 1, pausedSeconds: 0 } });
    const first = paceOfAgent(momentsOfAgent(events, agent(1)), { ...agent(1), state: SHIFT_STATES.ended }, 0);
    expect([first.startAt, first.endAt, first.tookSeconds]).toEqual([at(10), at(22), 7 * 60]);
    const second = paceOfAgent(momentsOfAgent(events, agent(2)), { ...agent(2), state: SHIFT_STATES.armed }, Date.parse(at(30)));
    expect(second.tookSeconds).toBe(19 * 60);
  });
});

describe("the order of the shifts that stand alike", () => {
  it("has the tenth shift of a day before its second", () => {
    const names = ["2026-12-24-shift-2", "2026-12-24", "2026-12-24-shift-10"].map((id) => emptyShift(id));
    expect(byStanding(names).map(({ id }) => id)).toEqual(["2026-12-24-shift-10", "2026-12-24-shift-2", "2026-12-24"]);
  });
});
