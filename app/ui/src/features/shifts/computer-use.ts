import type { ComputerFigures, ComputerSample, ComputerUse } from "@contracts/computer-use";
import type { ShiftPause } from "@contracts/shifts";

/** The setting that turns the recording on and off, by its name in the rules file. */
export const RECORDING_SETTING = "shift.recordComputerUse";

/** What a shift uses of the computer, in the order its page shows it. */
export const MEASURES = ["memory", "processor", "disk", "agents"] as const satisfies readonly (keyof ComputerFigures)[];
export type Measure = (typeof MEASURES)[number];

/** The answer with whatever its core leaves out read as unknown: the screens can be newer than the core that serves them. */
export const completeUse = (answer: Partial<ComputerUse>): ComputerUse => ({
  recording: answer.recording ?? true,
  now: answer.now ?? null,
  highest: answer.highest ?? null,
  samples: answer.samples ?? [],
  computer: { memory: answer.computer?.memory ?? null, cores: answer.computer?.cores ?? null },
});

/** One figure; null when it could not be read. */
export const figureOf = (figures: Partial<ComputerFigures> | null, measure: Measure): number | null => figures?.[measure] ?? null;

/** A figure that was read, and when. */
export interface Reading {
  readonly at: number;
  readonly value: number;
}

/** The highest reading of one measure, the first of them when it was reached more than once; null when it was never read. */
export const peakOf = (samples: readonly ComputerSample[], measure: Measure): Reading | null =>
  samples.reduce<Reading | null>((highest, sample) => {
    const value = figureOf(sample, measure);
    return value === null || (highest !== null && value <= highest.value) ? highest : { at: sample.at, value };
  }, null);

/** The time a chart covers, in epoch milliseconds. */
export interface TimeAxis {
  readonly from: number;
  readonly to: number;
}

/** From the first sample to the last; null when there is none. */
export const axisOf = (samples: readonly ComputerSample[]): TimeAxis | null => {
  const [first, last] = [samples[0], samples.at(-1)];
  return first === undefined || last === undefined ? null : { from: first.at, to: last.at };
};

/** Where a time falls on the axis, from 0 at its start to 1 at its end; an axis of one moment has it in the middle. */
export const placeOf = ({ from, to }: TimeAxis, at: number): number => (from === to ? 0.5 : (at - from) / (to - from));

/** How high a value stands, from 0 at the bottom to 1 at the highest. */
export const heightOf = (value: number, highest: number): number => (highest === 0 ? 0 : value / highest);

/** The sample taken closest to a time; null when there is none. */
export const closestTo = (samples: readonly ComputerSample[], at: number): ComputerSample | null =>
  samples.reduce<ComputerSample | null>((closest, sample) => (closest === null || Math.abs(sample.at - at) < Math.abs(closest.at - at) ? sample : closest), null);

const isPausedBetween = (pauses: readonly ShiftPause[], from: number, to: number): boolean =>
  pauses.some((pause) => Date.parse(pause.from) < to && (pause.to === null || Date.parse(pause.to) > from));

/** One measure's readings in the pieces its line is drawn in: it breaks where a figure could not be read and where the shift was paused. */
export const strokesOf = (samples: readonly ComputerSample[], measure: Measure, pauses: readonly ShiftPause[]): readonly (readonly Reading[])[] => {
  const strokes: Reading[][] = [];
  let before: number | null = null;
  for (const sample of samples) {
    const value = figureOf(sample, measure);
    if (value === null) {
      before = null;
      continue;
    }
    const reading = { at: sample.at, value };
    const stroke = strokes.at(-1);
    if (stroke === undefined || before === null || isPausedBetween(pauses, before, sample.at)) strokes.push([reading]);
    else stroke.push(reading);
    before = sample.at;
  }
  return strokes;
};

/** The sides of the square a chart is drawn in, which the page stretches to the room it has. */
export const CHART_SIDE = 100;

/** The line of one measure and the area under it, as the paths of an SVG. Agents come and go whole, so their line goes in steps. */
export const drawingOf = (samples: readonly ComputerSample[], measure: Measure, pauses: readonly ShiftPause[]): { readonly line: string; readonly area: string } => {
  const [axis, peak] = [axisOf(samples), peakOf(samples, measure)];
  if (axis === null || peak === null) return { line: "", area: "" };
  const x = (at: number): string => (placeOf(axis, at) * CHART_SIDE).toFixed(2);
  const y = (value: number): string => ((1 - heightOf(value, peak.value)) * CHART_SIDE).toFixed(2);
  const move = ({ at, value }: Reading): string => (measure === "agents" ? `H${x(at)}V${y(value)}` : `L${x(at)} ${y(value)}`);
  const drawn = strokesOf(samples, measure, pauses).flatMap(([first, ...rest]) => {
    if (first === undefined) return [];
    const start = `M${x(first.at)} ${y(first.value)}`;
    // A reading on its own is a line of no length, which its round ends draw as a dot.
    if (rest.length === 0) return [{ line: `${start}h0`, area: "" }];
    const line = `${start}${rest.map(move).join("")}`;
    return [{ line, area: `${line}V${String(CHART_SIDE)}H${x(first.at)}Z` }];
  });
  return { line: drawn.map((piece) => piece.line).join(""), area: drawn.map((piece) => piece.area).join("") };
};
