import { describe, expect, it } from "vitest";
import { dueBetween, instantOf, nextDue, pausedAt } from "./next-due.js";
import { parseSchedule, type Schedule } from "./schedule.js";

const record = (fields: Record<string, string>, prompt = "Review open pull requests") =>
  `---\n${Object.entries({ id: "aq0c", scope: "project", name: "Morning", status: "active", kind: "prompt", overlap: "skip", missed: "run", created: "2026-01-01 00:00 (UTC+00:00)", ...fields })
    .map(([key, value]) => `${key}: ${value}`)
    .join("\n")}\n---\n# Morning\n\n## Prompt\n\n${prompt}\n`;

const schedule = (fields: Record<string, string>): Schedule => parseSchedule(record(fields), "morning-aq0c.md", "/work/api");

describe("reading a schedule record", () => {
  it("reads every field the scheduler acts on", () => {
    const parsed = schedule({ cadence: "weekly", weekdays: "mon,fri", time: "09:00", timezone: "Asia/Dubai", limit: "30", until: "2026-12-31" });
    expect(parsed).toMatchObject({ cadence: "weekly", weekdays: ["mon", "fri"], time: "09:00", timezone: "Asia/Dubai", limitMinutes: 30, prompt: "Review open pull requests" });
    expect(parsed.createdAt.toISOString()).toBe("2026-01-01T00:00:00.000Z");
  });

  it("names a field it cannot act on", () => {
    expect(() => schedule({ cadence: "fortnightly" })).toThrow(/cadence/);
    expect(() => schedule({ cadence: "daily", time: "25:00" })).toThrow(/time/);
  });
});

describe("the next due time", () => {
  const zone = "UTC";

  it("counts intervals from when the schedule was made", () => {
    const every15 = schedule({ cadence: "minutes", every: "15" });
    expect(nextDue(every15, new Date("2026-01-01T00:20:00Z"), zone)?.toISOString()).toBe("2026-01-01T00:30:00.000Z");
    const every2h = schedule({ cadence: "hours", every: "2" });
    expect(nextDue(every2h, new Date("2026-01-01T04:00:00Z"), zone)?.toISOString()).toBe("2026-01-01T06:00:00.000Z");
  });

  it("finds daily, weekly and once times in the schedule's own zone", () => {
    const daily = schedule({ cadence: "daily", time: "04:05", timezone: "Asia/Dubai" });
    expect(nextDue(daily, new Date("2026-03-10T01:00:00Z"), zone)?.toISOString()).toBe("2026-03-11T00:05:00.000Z");
    const weekly = schedule({ cadence: "weekly", weekdays: "fri", time: "09:00" });
    expect(nextDue(weekly, new Date("2026-12-07T10:00:00Z"), zone)?.toISOString()).toBe("2026-12-11T09:00:00.000Z");
    const once = schedule({ cadence: "once", date: "2026-12-24", time: "18:00" });
    expect(nextDue(once, new Date("2026-12-01T00:00:00Z"), zone)?.toISOString()).toBe("2026-12-24T18:00:00.000Z");
    expect(nextDue(once, new Date("2026-12-25T00:00:00Z"), zone)).toBeNull();
  });

  it("follows the zone across a change of the clocks", () => {
    const daily = schedule({ cadence: "daily", time: "09:00", timezone: "America/New_York" });
    // 9:00 in New York is 14:00 UTC before the clocks change on 8 March 2026 and 13:00 after.
    expect(nextDue(daily, new Date("2026-03-07T15:00:00Z"), zone)?.toISOString()).toBe("2026-03-08T13:00:00.000Z");
    expect(nextDue(daily, new Date("2026-03-06T15:00:00Z"), zone)?.toISOString()).toBe("2026-03-07T14:00:00.000Z");
    // 2:30 does not exist on 8 March in New York; the run happens at the first real minute after the gap.
    const night = schedule({ cadence: "daily", time: "02:30", timezone: "America/New_York" });
    const due = nextDue(night, new Date("2026-03-08T05:00:00Z"), zone);
    expect(due?.toISOString()).toBe(instantOf(2026, 3, 8, 3, 30, "America/New_York").toISOString());
    expect(due?.toISOString()).toBe("2026-03-08T07:30:00.000Z");
  });

  it("runs a monthly schedule on the last day of a month that lacks its day", () => {
    const monthly = schedule({ cadence: "monthly", monthday: "31", time: "08:00" });
    expect(nextDue(monthly, new Date("2026-02-01T00:00:00Z"), zone)?.toISOString()).toBe("2026-02-28T08:00:00.000Z");
    expect(nextDue(monthly, new Date("2026-03-01T00:00:00Z"), zone)?.toISOString()).toBe("2026-03-31T08:00:00.000Z");
  });

  it("is paused through the last day of a pause, and lists the times a closed app missed", () => {
    const daily = schedule({ cadence: "daily", time: "04:00", until: "2026-12-07" });
    expect(pausedAt(daily, new Date("2026-12-07T23:00:00Z"), zone)).toBe(true);
    expect(pausedAt(daily, new Date("2026-12-08T00:00:00Z"), zone)).toBe(false);
    const missed = dueBetween(schedule({ cadence: "daily", time: "04:00" }), new Date("2026-12-01T05:00:00Z"), new Date("2026-12-04T05:00:00Z"), zone);
    expect(missed.map((time) => time.toISOString())).toEqual(["2026-12-02T04:00:00.000Z", "2026-12-03T04:00:00.000Z", "2026-12-04T04:00:00.000Z"]);
  });
});
