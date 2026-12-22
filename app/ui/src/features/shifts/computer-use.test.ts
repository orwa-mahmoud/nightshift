import type { ComputerSample } from "@contracts/computer-use";
import { PAUSE_REASONS } from "@contracts/shifts";
import { MINUTE_MS } from "@core/time";
import { describe, expect, it } from "vitest";
import { drawingOf, peakOf, strokesOf } from "./computer-use";

const START = Date.parse("2026-12-20T22:00:00Z");
const at = (minute: number): number => START + minute * MINUTE_MS;
const sample = (minute: number, over: Partial<ComputerSample> = {}): ComputerSample => ({ at: at(minute), memory: 100, processor: 1, disk: 1, agents: 1, insideSession: false, ...over });
const minutesOf = (strokes: ReturnType<typeof strokesOf>) => strokes.map((stroke) => stroke.map((reading) => (reading.at - START) / MINUTE_MS));

describe("the line of a figure over a shift", () => {
  it("breaks where the figure could not be read, instead of falling to zero", () => {
    const samples = [sample(0), sample(1), sample(2, { memory: null }), sample(3)];
    expect(minutesOf(strokesOf(samples, "memory", []))).toEqual([[0, 1], [3]]);
    expect(minutesOf(strokesOf(samples, "disk", []))).toEqual([[0, 1, 2, 3]]);
  });

  it("breaks over a pause, and not for one that began after the last sample", () => {
    const isoOf = (minute: number): string => new Date(at(minute)).toISOString();
    const samples = [sample(0), sample(1), sample(60), sample(61)];
    const pauses = [{ from: isoOf(2), to: isoOf(59), why: PAUSE_REASONS.owner, said: null }, { from: isoOf(62), to: null, why: PAUSE_REASONS.deadline, said: null }];
    expect(minutesOf(strokesOf(samples, "memory", pauses))).toEqual([[0, 1], [60, 61]]);
  });

  it("draws a shift of one sample, and a figure that stayed at zero, with real places", () => {
    expect(drawingOf([sample(0)], "memory", [])).toEqual({ line: "M50.00 0.00h0", area: "" });
    expect(drawingOf([sample(0, { processor: 0 }), sample(1, { processor: 0 })], "processor", []).line).toBe("M0.00 100.00L100.00 100.00");
  });
});

describe("the highest reading", () => {
  it("is the first time the figure was reached, and nothing when it was never read", () => {
    const samples = [sample(0), sample(1, { memory: 300, disk: null }), sample(2, { memory: 300, disk: null }), sample(3, { disk: null })];
    expect(peakOf(samples, "memory")).toEqual({ at: at(1), value: 300 });
    expect(peakOf(samples.slice(1), "disk")).toBeNull();
  });
});
