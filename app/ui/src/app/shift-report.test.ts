import type { ShiftDetail } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import { describe, expect, it } from "vitest";
import { reportOf } from "./shift-report";

const helper = (itemId: string, state: string) => ({ id: `night-helper-${itemId}`, role: "builder", itemId, state, number: null, models: [] });
const item = (number: number, id: string, state: string) => ({ number, id, title: `Item ${String(number)}.`, state, receiptId: null, criteria: [], builder: null });
const SHIFT = {
  id: "night", title: "Night", state: "armed", open: 3, ticked: 1, stopped: 0, closed: 0, openItemId: "b2bb", checks: [],
  items: [item(1, "a1aa", "ticked"), item(2, "b2bb", "open"), item(3, "c3cc", "open"), item(4, "d4dd", "open")],
  agents: [helper("a1aa", "ended"), helper("b2bb", "ended"), helper("c3cc", "armed"), helper("d4dd", "ended")],
} as unknown as ShiftDetail;
const ended = (itemId: string, left: TimelineEvent["left"], said: string | null): TimelineEvent => ({ id: `ended-${itemId}`, kind: "agent-ended", at: "2026-12-17T00:13:09Z", itemId, decisionId: null, title: null, role: "builder", number: null, failed: left !== null, left, said });

describe("what an agent is told of a shift", () => {
  it("says what each helper does now, and why one left, in words it can repeat", () => {
    const report = reportOf(SHIFT, [ended("a1aa", null, null), ended("b2bb", null, null), ended("d4dd", "out-of-usage", "weekly limit reached")]);
    expect(report.now).toBe("running");
    expect(report.agents.map((each) => each.now)).toEqual([
      "finished, and its work is in",
      "finished its work; the Coordinator checks it and brings it in",
      "at work",
      "left before it was done: out-of-usage, weekly limit reached",
    ]);
  });
});
