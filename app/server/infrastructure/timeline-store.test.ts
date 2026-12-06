import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { TIMELINE_KINDS } from "../../contracts/timeline.js";
import type { TimelineEvent } from "../../contracts/timeline.js";
import { buildTimeline } from "../domain/runs/timeline.js";
import { fileSystemTimelineReader } from "./timeline-store.js";

const harbor = fileURLToPath(new URL("../../fixtures/harbor", import.meta.url));

const row = (event: TimelineEvent): string =>
  [event.kind, event.at, event.itemId ?? "", event.decisionId ?? "", event.title ?? ""].join("|");

describe("fixture timelines", () => {
  it("orders the filed shift from start to clock-out at the times the records give", async () => {
    const records = await fileSystemTimelineReader.read(harbor, "2026-11-18~export-notes");
    expect(records).toBeDefined();
    if (records === undefined) return;
    const events = buildTimeline(records);
    expect(events.map(row)).toEqual([
      "start|2026-11-18T06:00:00+04:00|||",
      "item-started|2026-11-18T06:00:00+04:00|w1ex||Write the folder export.",
      "item-finished|2026-11-18T07:00:00+04:00|w1ex||Write the folder export.",
      "decision-parked|2026-11-18T07:05:00+04:00|n2co|k7qm|Keep the column name",
      "item-started|2026-11-18T07:10:00+04:00|n2co||Keep the column heading.",
      "usage-limit|2026-11-18T07:10:00+04:00|||",
      "helper-joined|2026-11-18T07:12:00+04:00|n2co||Keep the column heading.",
      "revival|2026-11-18T07:30:00+04:00|n2co||",
      "helper-ended|2026-11-18T08:05:00+04:00|n2co||Keep the column heading.",
      "item-finished|2026-11-18T08:15:00+04:00|n2co||Keep the column heading.",
      "clock-out|2026-11-18T08:20:00+04:00|||",
    ]);
    expect(events[0]?.id).toBe(`start::${String(Date.parse("2026-11-18T06:00:00+04:00") / 1000)}`);
    expect(events.map((event) => event.kind)).toEqual([
      TIMELINE_KINDS.start,
      TIMELINE_KINDS.itemStarted,
      TIMELINE_KINDS.itemFinished,
      TIMELINE_KINDS.decisionParked,
      TIMELINE_KINDS.itemStarted,
      TIMELINE_KINDS.usageLimit,
      TIMELINE_KINDS.helperJoined,
      TIMELINE_KINDS.revival,
      TIMELINE_KINDS.helperEnded,
      TIMELINE_KINDS.itemFinished,
      TIMELINE_KINDS.clockOut,
    ]);
  });

  it("orders the open shift, including a decision that was answered", async () => {
    const records = await fileSystemTimelineReader.read(harbor, "tidy-logs");
    expect(records).toBeDefined();
    if (records === undefined) return;
    expect(buildTimeline(records).map(row)).toEqual([
      "start|2026-12-01T22:00:00+04:00|||",
      "item-started|2026-12-01T22:00:00+04:00|t1dy||Drop empty log lines.",
      "decision-parked|2026-12-01T22:05:00+04:00|t1dy|a9ns|Ship the tidy pass tonight",
      "decision-answered|2026-12-01T22:20:00+04:00|t1dy|a9ns|Ship the tidy pass tonight",
      "item-finished|2026-12-01T22:30:00+04:00|t1dy||Drop empty log lines.",
      "item-started|2026-12-01T22:31:00+04:00|r0un||Leave the running shift a note.",
    ]);
  });
});
