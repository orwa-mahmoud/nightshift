import type { TimelineEvent, TimelineKind } from "@contracts/timeline";
import { AGENT_ROLES, MODEL_RUNS, SHIFT_STATES, type ModelWork } from "@contracts/shifts";
import { LEAVE_REASONS, TIMELINE_KINDS } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { emptyShift } from "../../../test/shift";
import { allTokens, byStanding, countedTo, modelTotals, momentsOfAgent, paceOf, paceOfAgent, sumOfModels, withAgents } from "./shift-insights";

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
    ]);
    expect(pace.tookSeconds).toBe(40 * 60);
    expect(pace.oneAfterAnotherSeconds).toBe((20 + 25 + 25) * 60);
    expect(pace.peak).toBe(3);
    // The counts are the records' own: an answer with no recorded time has no event to count.
  });

  it("leaves a pause out of the item that was in hand", () => {
    const pace = paceOf([event(TIMELINE_KINDS.start, 0), event(TIMELINE_KINDS.itemStarted, 0, "a"), event(TIMELINE_KINDS.clockOut, 10), event(TIMELINE_KINDS.decisionParked, 20), event(TIMELINE_KINDS.start, 50), event(TIMELINE_KINDS.itemFinished, 55, "a"), event(TIMELINE_KINDS.clockOut, 55)]);
    expect(pace.oneAfterAnotherSeconds).toBe(15 * 60);
  });

  it("ends at the clock-out, whatever is parked in a talk after it", () => {
    const pace = paceOf([event(TIMELINE_KINDS.start, 0), event(TIMELINE_KINDS.clockOut, 20), event(TIMELINE_KINDS.decisionParked, 50)]);
    expect([pace.endAt, pace.tookSeconds]).toEqual([at(20), 20 * 60]);
  });

  it("stops an item's time when its last agent ended and the Coordinator is at another, and goes on when somebody is at it again", () => {
    const events = [event(TIMELINE_KINDS.start, 0), event(TIMELINE_KINDS.itemStarted, 0, "a"), event(TIMELINE_KINDS.agentJoined, 1, "a"), event(TIMELINE_KINDS.itemStarted, 5, "b"), event(TIMELINE_KINDS.agentEnded, 10, "a")];
    const until = { shift: Date.parse(at(50)), items: Date.parse(at(50)) };
    const left = paceOf(events, until);
    expect([...left.workingSince.keys()]).toEqual(["b"]);
    expect([...left.begun]).toEqual(["a", "b"]);
    expect(left.oneAfterAnotherSeconds).toBe((10 + 45) * 60);
    const again = paceOf([...events, event(TIMELINE_KINDS.agentJoined, 30, "a")], until);
    expect(again.workingSince.get("a")).toBe(at(30));
    expect(again.oneAfterAnotherSeconds).toBe((10 + 20 + 45) * 60);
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
    ]);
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
    ]);
    expect(pace.startAt).toBe(at(40));
    expect(pace.tookSeconds).toBe(5 * 60);
  });

  it("names the items started and not yet finished, with the moment each started", () => {
    const pace = paceOf([event(TIMELINE_KINDS.itemStarted, 0, "a"), event(TIMELINE_KINDS.itemFinished, 10, "a"), event(TIMELINE_KINDS.itemStarted, 12, "b")]);
    expect([...pace.workingSince.entries()]).toEqual([["b", at(12)]]);
  });
});

describe("the time of a shift nobody ended", () => {
  const ms = (minute: number) => Date.parse(at(minute));
  const events = [event(TIMELINE_KINDS.start, 0), event(TIMELINE_KINDS.itemStarted, 0, "a"), event(TIMELINE_KINDS.itemFinished, 10, "a"), event(TIMELINE_KINDS.itemStarted, 10, "b")];

  it("runs on to now with the item in hand, though nothing was recorded since that item started", () => {
    const pace = paceOf(events, countedTo({ state: SHIFT_STATES.armed }, ms(50)));
    expect([pace.tookSeconds, pace.oneAfterAnotherSeconds, pace.peak]).toEqual([50 * 60, 50 * 60, 1]);
  });

  it("runs on through a usage limit, while the item in hand stops where the work did, whatever the watchman records since", () => {
    const waits = countedTo({ state: SHIFT_STATES.armed, idleSince: at(30) }, ms(50));
    const pace = paceOf([...events, event(TIMELINE_KINDS.agentJoined, 40, null)], waits);
    expect([pace.tookSeconds, pace.oneAfterAnotherSeconds]).toEqual([50 * 60, 30 * 60]);
  });

  it("stops with the work once whoever worked it is gone, and with the last record once it ended", () => {
    const gone = countedTo({ state: SHIFT_STATES.armed, gone: LEAVE_REASONS.crashed, idleSince: at(30) }, ms(50));
    expect(paceOf(events, gone).tookSeconds).toBe(30 * 60);
    expect(paceOf(events, countedTo({ state: SHIFT_STATES.ended }, ms(50))).tookSeconds).toBe(10 * 60);
  });

  it("does not count on after a clock-out", () => {
    expect(paceOf([...events, event(TIMELINE_KINDS.clockOut, 20)], countedTo({ state: SHIFT_STATES.armed }, ms(50))).tookSeconds).toBe(20 * 60);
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

describe("the models that worked a shift", () => {
  const did = (model: string, over: Partial<ModelWork> = {}): ModelWork => ({ ran: MODEL_RUNS.own, host: "claude", connection: null, model, agents: 1, seconds: 60, tokens: { input: 1, cacheWrite: 0, cacheRead: 0, output: 5, reasoning: 0 }, unsplitTokens: 0, untold: 0, untimed: 0, ...over });
  const builder = emptyShift("night-builder-a", { role: AGENT_ROLES.builder, parentId: "night", work: [did("claude-opus-5-6"), did("grok-4.7", { host: "cursor" })] });
  const shift = emptyShift("night", {
    agents: [builder],
    work: [did("claude-opus-5-6"), did("claude-haiku-5-5", { ran: MODEL_RUNS.subagent, agents: 5 }), did("grok-4.7", { ran: MODEL_RUNS.helper, host: "cursor", agents: 9, untold: 2, untimed: 4, unsplitTokens: 100 })],
  });

  it("are one row for each model of a host, with everyone who ran it", () => {
    const totals = modelTotals(shift);
    expect(totals.map(({ name, as, seconds }) => [name, as.map(({ role, count }) => `${role} ${String(count)}`), seconds])).toEqual([
      ["Grok 4.7", ["helper 9", "builder 1"], 120],
      ["Opus 5.6", ["coordinator 1", "builder 1"], 120],
      ["Haiku 5.5", ["subagent 5"], 60],
    ]);
    expect(totals.map(allTokens)).toEqual([112, 12, 6]);
    expect([totals[0]?.untold, totals[0]?.untimed]).toEqual([2, 4]);
  });

  it("add up to the figures of the shift in a list", () => {
    const whole = withAgents(shift, [shift, builder]);
    expect(whole.time.workingSeconds).toBe(300);
    expect(whole.tokens.output).toBe(25);
    expect(whole.models).toHaveLength(3);
  });

  it("have a total that is the exact sum of what each of them shows, with everyone it misses", () => {
    const totals = modelTotals(shift);
    const sum = sumOfModels(totals);
    expect(allTokens(sum)).toBe(totals.reduce((all, model) => all + allTokens(model), 0));
    expect(sum.tokens).toEqual({ input: 5, cacheWrite: 0, cacheRead: 0, output: 25, reasoning: 0 });
    expect([sum.unsplit, sum.untold, sum.untimed]).toEqual([100, 2, 4]);
  });

  it("are read from the run's own figures when the core does not send them", () => {
    const old = emptyShift("old", { models: [{ host: "codex", connection: null, model: "gpt-6.3" }], time: { workingSeconds: 90, pausedSeconds: 0 }, tokens: { input: 0, cacheWrite: 0, cacheRead: 0, output: 7, reasoning: 0 } });
    expect(modelTotals(old).map((model) => [model.seconds, allTokens(model)])).toEqual([[90, 7]]);
  });
});
