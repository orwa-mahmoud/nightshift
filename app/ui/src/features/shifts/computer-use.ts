import type { ComputerSample, ComputerUse } from "@contracts/computer-use";
import type { ShiftPause } from "@contracts/shifts";
import { computerOf, figureOf, limitsOf, type Measure } from "@shared/computer-use/figures";
import { axisOf, drawnOn, highestOf, type Reading, strokesOf as strokesOfLine } from "@shared/computer-use/time-line";

/** The answer with whatever its core leaves out read as unknown: the screens can be newer than the core that serves them. */
export const completeUse = (answer: Partial<ComputerUse>): ComputerUse => ({
  recording: answer.recording ?? true,
  now: answer.now ?? null,
  highest: answer.highest ?? null,
  limits: limitsOf(answer),
  samples: answer.samples ?? [],
  computer: computerOf(answer),
});

/** The highest reading of one measure; null when it was never read. */
export const peakOf = (samples: readonly ComputerSample[], measure: Measure): Reading | null => highestOf(samples, (sample) => figureOf(sample, measure));

const isPausedBetween = (pauses: readonly ShiftPause[], from: number, to: number): boolean =>
  pauses.some((pause) => Date.parse(pause.from) < to && (pause.to === null || Date.parse(pause.to) > from));

/** One measure's readings in the pieces its line is drawn in: it breaks where a figure could not be read and where the shift was paused. */
export const strokesOf = (samples: readonly ComputerSample[], measure: Measure, pauses: readonly ShiftPause[]): readonly (readonly Reading[])[] =>
  strokesOfLine(samples, (sample) => figureOf(sample, measure), (from, to) => isPausedBetween(pauses, from, to));

/** The line of one measure and the area under it, as the paths of an SVG. Agents come and go whole, so their line goes in steps. */
export const drawingOf = (samples: readonly ComputerSample[], measure: Measure, pauses: readonly ShiftPause[]): { readonly line: string; readonly area: string } => {
  const [axis, peak] = [axisOf(samples), peakOf(samples, measure)];
  return axis === null || peak === null ? { line: "", area: "" } : drawnOn(axis, peak.value, strokesOf(samples, measure, pauses), measure === "agents");
};
