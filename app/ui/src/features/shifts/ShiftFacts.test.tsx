import { BRANCH_NAMED_BY, SHIFT_STATES, SHIFT_WATCH, type ShiftDetail } from "@contracts/shifts";
import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderWithProviders } from "../../../test/render";
import { emptyShift } from "../../../test/shift";
import type { ShiftPace } from "./shift-insights";
import { ShiftFacts } from "./ShiftFacts";

const PACE: ShiftPace = { startAt: "2026-12-27T10:04:00Z", endAt: "2026-12-27T11:19:00Z", tookSeconds: 4500, oneAfterAnotherSeconds: null, peak: 1, workingSince: new Map(), decisionsParked: 0, decisionsAnswered: 0 };
const worked = (over: Partial<ShiftDetail>): ShiftDetail => emptyShift("night", { time: { workingSeconds: 60, pausedSeconds: 0 }, ...over });

/** Each fact on show, by its name. */
const factsOf = async (shift: ShiftDetail, pace: ShiftPace = PACE): Promise<Record<string, string>> => {
  renderWithProviders(<ShiftFacts shift={shift} pace={pace} />);
  const list = await screen.findByTestId("shift-facts");
  const values = within(list).queryAllByRole("definition").map((value) => value.textContent);
  return Object.fromEntries(within(list).queryAllByRole("term").map((name, at) => [name.textContent, values[at] ?? ""]));
};

describe("what is known of a shift", () => {
  it("says of a running shift since when, on which branch, that it is watched and how much waits", async () => {
    const facts = await factsOf(
      worked({ state: SHIFT_STATES.armed, branch: { name: "feat/lights", namedBy: BRANCH_NAMED_BY.default, instruction: null }, watchman: { host: "claude", everyMinutes: 10 } }),
      { ...PACE, decisionsParked: 3, decisionsAnswered: 1 },
    );
    expect(facts.When).toMatch(/^since Dec 27, 2026/);
    expect(facts.Branch).toBe("feat/lightsdefault name");
    expect(facts.Watchman).toBe("On, looks every 10 minStarts Claude Code again if it stops");
    expect(facts.Decisions).toBe("1 of 3 answered");
  });

  it("says from when to when a finished shift ran, and only what is known of it", async () => {
    const facts = await factsOf(worked({}));
    expect(Object.keys(facts)).toEqual(["When"]);
    expect(facts.When).toMatch(/Dec 27, 2026.*–/);
  });

  it("says that the watchman is off, and nothing at all of a shift that never ran", async () => {
    expect(await factsOf(emptyShift("new", { watch: SHIFT_WATCH.off }), { ...PACE, startAt: null, endAt: null })).toEqual({ Watchman: "Off in the settings" });
  });
});
