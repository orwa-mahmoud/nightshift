import { describe, expect, it } from "vitest";
import { modelChoices, PERIODS, periodBounds, usageQuery } from "./usage-filter";

const seconds = (date: Date): number => Math.floor(date.getTime() / 1000);

describe("the usage filter", () => {
  const now = new Date(2026, 11, 11, 15, 30);

  it("bounds a rolling period by local midnights, today included", () => {
    expect(periodBounds(PERIODS.all, now)).toEqual({});
    expect(periodBounds(PERIODS.today, now)).toEqual({ from: seconds(new Date(2026, 11, 11)), to: seconds(new Date(2026, 11, 12)) });
    expect(periodBounds(PERIODS.week, now)).toEqual({ from: seconds(new Date(2026, 11, 5)), to: seconds(new Date(2026, 11, 12)) });
    expect(periodBounds(PERIODS.month, now)?.from).toBe(seconds(new Date(2026, 10, 12)));
  });

  it("counts a custom range's last day in full, and nothing for a reversed or unreadable range", () => {
    expect(periodBounds(PERIODS.custom, now, { from: "2026-11-30", to: "2026-12-01" })).toEqual({
      from: seconds(new Date(2026, 10, 30)),
      to: seconds(new Date(2026, 11, 2)),
    });
    expect(periodBounds(PERIODS.custom, now, { from: "2026-12-02", to: "2026-12-01" })).toBeUndefined();
    expect(periodBounds(PERIODS.custom, now, { from: "2026-02-30", to: "2026-03-01" })).toBeUndefined();
    expect(periodBounds(PERIODS.custom, now, { from: null, to: "2026-03-01" })).toBeUndefined();
  });

  it("offers one choice per model name, carrying every spelling of it", () => {
    expect(modelChoices(["claude-opus-5-5", "grok-4.7-xhigh", "Grok-4.7-256K-Extra-High", "unknown"])).toEqual([
      { name: "Grok 4.7", models: ["grok-4.7-xhigh", "Grok-4.7-256K-Extra-High"] },
      { name: "Opus 5.5", models: ["claude-opus-5-5"] },
    ]);
  });

  it("asks the server for each spelling of the chosen model", () => {
    expect(usageQuery({})).toBe("");
    expect(usageQuery({ from: 1, to: 2, models: ["a b", "c"] })).toBe("?from=1&to=2&model=a+b&model=c");
  });
});
