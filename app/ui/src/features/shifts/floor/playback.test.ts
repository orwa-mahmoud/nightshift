import { describe, expect, it } from "vitest";
import { playbackTimes } from "./playback";
import { SIX_EVENTS } from "./six-shifts.fixture";

const returns = SIX_EVENTS.filter((moment) => moment.kind === "agent-ended" && !moment.failed).map((moment, i) => ({ ...moment, at: new Date(1000 * i).toISOString() }));

describe("parallel handoffs", () => {
  it("frames nearby returns together irrespective of arrival order", () => {
    expect(playbackTimes(returns.toReversed())).toEqual([2000]);
  });

  it("preserves a question between deliveries and an item completion at the same time", () => {
    const separate = SIX_EVENTS.filter((moment) => moment.kind === "decision-parked" || moment.kind === "item-finished")
      .map((moment) => ({ ...moment, at: new Date(moment.kind === "decision-parked" ? 500 : 2000).toISOString() }));
    expect(playbackTimes([...returns, ...separate])).toEqual([0, 500, 1000, 2000]);
  });
});
