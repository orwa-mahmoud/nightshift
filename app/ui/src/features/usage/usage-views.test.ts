import type { UsageTotals } from "@contracts/history";
import { describe, expect, it } from "vitest";
import { modelEntries } from "./usage-views";

const totals = (workingSeconds: number, output: number | null): UsageTotals => ({
  workingSeconds,
  pausedSeconds: 0,
  pauses: [],
  input: output,
  cacheWrite: null,
  cacheRead: null,
  output,
  reasoning: null,
});

describe("usage by model", () => {
  it("keeps what each account of an agent used of one model apart", () => {
    const entries = modelEntries([
      { model: "claude-opus-5-5", host: "claude", connection: null, totals: totals(50, 10) },
      { model: "claude-opus-5-5", host: "claude", connection: "work", totals: totals(70, 20) },
    ]);
    expect(entries.map((entry) => [entry.name, entry.hosts, entry.totals.workingSeconds])).toEqual([["Opus 5.5", ["claude/work"], 70], ["Opus 5.5", ["claude"], 50]]);
  });

  it("adds up every spelling of one model in one row, longest first, and keeps an unnamed model apart", () => {
    const entries = modelEntries([
      { model: "grok-4.7-xhigh", host: "cursor", connection: null, totals: totals(100, null) },
      { model: "claude-opus-5-5", host: "claude", connection: null, totals: totals(50, 10) },
      { model: "Grok-4.7-256K-Extra-High", host: "cursor", connection: null, totals: totals(200, 30) },
      { model: "-", host: null, connection: null, totals: totals(5, null) },
    ]);
    expect(entries.map((entry) => [entry.name, entry.hosts, entry.totals.workingSeconds, entry.totals.output])).toEqual([
      ["Grok 4.7", ["cursor"], 300, 30],
      ["Opus 5.5", ["claude"], 50, 10],
      [null, [], 5, null],
    ]);
  });
});
