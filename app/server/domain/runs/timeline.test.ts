import { describe, expect, it } from "vitest";
import { TIMELINE_KINDS } from "../../../contracts/timeline.js";
import { buildTimeline, type TimelineRecords } from "./timeline.js";

const records = (over: Partial<TimelineRecords> = {}): TimelineRecords => ({
  runId: "sample",
  punchList: "- [ ] **1. One thing.** <!-- id: abcd -->\n",
  shiftLog: null,
  ended: null,
  pauses: null,
  resumes: null,
  marks: null,
  mornings: [],
  decisions: [],
  receipts: [],
  ledgers: [],
  workers: [],
  ...over,
});

const stamp = (kind: string, at: string): string => `${kind}@${at}`;

describe("timeline records", () => {
  it("keeps a start, a usage limit and one clock-out, and skips a note and a revival that did not happen", () => {
    const events = buildTimeline(
      records({
        shiftLog: [
          "2026-12-01 22:00 (UTC+04:00) · shift started",
          "2026-12-01 22:10 (UTC+04:00) · watchman: the last worker ended blocked — not reviving until Start is run again",
          "2026-12-01 22:11 (UTC+04:00) · note added during the run",
          "2026-12-01 22:12:04 +0400 · usage limit — stop released",
          "2026-12-01 22:20 (UTC+04:00) · shift ended",
        ].join("\n"),
        ended: "endedAt=1796149200\n",
      }),
    );
    expect(events.map((event) => stamp(event.kind, event.at))).toEqual([
      stamp(TIMELINE_KINDS.start, "2026-12-01T22:00:00+04:00"),
      stamp(TIMELINE_KINDS.usageLimit, "2026-12-01T22:12:04+04:00"),
      stamp(TIMELINE_KINDS.clockOut, "2026-12-01T22:20:00+04:00"),
    ]);
    expect(events[0]?.id).toBe("start::1796148000");
  });

  it("reads a parked decision, its answer, and a notice as a revival rather than a decision", () => {
    const events = buildTimeline(
      records({
        decisions: [
          {
            name: "keep-it-abcd.md",
            markdown: [
              "---",
              "kind: decision",
              "id: abcd",
              "item: abcd",
              "created: 2026-12-01 22:05 (UTC+04:00)",
              "answered: 2026-12-01 22:15 (UTC+04:00)",
              "---",
              "# Keep it",
            ].join("\n"),
          },
          {
            name: "notice-revived-efgh.md",
            markdown: [
              "---",
              "kind: decision",
              "id: efgh",
              "item: abcd",
              "created: 2026-12-01 22:30 (UTC+04:00)",
              "answered:",
              "---",
              "# [notice] the watchman revived it",
            ].join("\n"),
          },
        ],
      }),
    );
    expect(events.map((event) => [event.kind, event.at, event.itemId, event.decisionId, event.title])).toEqual([
      [TIMELINE_KINDS.decisionParked, "2026-12-01T22:05:00+04:00", "abcd", "abcd", "Keep it"],
      [TIMELINE_KINDS.decisionAnswered, "2026-12-01T22:15:00+04:00", "abcd", "abcd", "Keep it"],
      [TIMELINE_KINDS.revival, "2026-12-01T22:30:00+04:00", "abcd", null, null],
    ]);
  });

  it("treats a helper's log line and its worker result in the same minute as one join and one end", () => {
    const events = buildTimeline(
      records({
        shiftLog: [
          "2026-12-01 22:12 (UTC+04:00) · helper sample-helper-abcd started on item abcd",
          "2026-12-01 22:40 (UTC+04:00) · helper sample-helper-abcd clocked out: the worker finished",
        ].join("\n"),
        workers: [{ itemId: "abcd", text: "started=2026-12-01 22:12:08 (UTC+04:00)\nended=2026-12-01 22:40:02 (UTC+04:00)\n" }],
      }),
    );
    expect(events.map((event) => [event.kind, event.at, event.itemId, event.title])).toEqual([
      [TIMELINE_KINDS.helperJoined, "2026-12-01T22:12:00+04:00", "abcd", "One thing."],
      [TIMELINE_KINDS.helperEnded, "2026-12-01T22:40:00+04:00", "abcd", "One thing."],
    ]);
  });
});
