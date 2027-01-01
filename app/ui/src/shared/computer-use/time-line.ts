/** A figure that was read, and when. */
export interface Reading {
  readonly at: number;
  readonly value: number;
}

/** Anything read at one moment, in epoch milliseconds. */
interface Moment {
  readonly at: number;
}

/** The figure a line draws of each moment; null for one that could not be read. */
type ValueOf<T> = (moment: T) => number | null;

/** The time a chart covers, in epoch milliseconds. */
export interface TimeAxis {
  readonly from: number;
  readonly to: number;
}

/** The highest reading, the first of them when it was reached more than once; null when nothing was read. */
export const highestOf = <T extends Moment>(moments: readonly T[], valueOf: ValueOf<T>): Reading | null =>
  moments.reduce<Reading | null>((highest, moment) => {
    const value = valueOf(moment);
    return value === null || (highest !== null && value <= highest.value) ? highest : { at: moment.at, value };
  }, null);

/** From the first moment to the last; null when there is none. */
export const axisOf = (moments: readonly Moment[]): TimeAxis | null => {
  const [first, last] = [moments[0], moments.at(-1)];
  return first === undefined || last === undefined ? null : { from: first.at, to: last.at };
};

/** Where a time falls on the axis, from 0 at its start to 1 at its end; an axis of one moment has it in the middle. */
export const placeOf = ({ from, to }: TimeAxis, at: number): number => (from === to ? 0.5 : (at - from) / (to - from));

/** How high a value stands, from 0 at the bottom to 1 at the highest. */
export const heightOf = (value: number, highest: number): number => (highest === 0 ? 0 : value / highest);

/** The moment closest to a time; null when there is none. */
export const closestTo = <T extends Moment>(moments: readonly T[], at: number): T | null =>
  moments.reduce<T | null>((closest, moment) => (closest === null || Math.abs(moment.at - at) < Math.abs(closest.at - at) ? moment : closest), null);

/** The readings in the pieces a line is drawn in: it breaks where a figure could not be read and where `isBroken` says so. */
export const strokesOf = <T extends Moment>(moments: readonly T[], valueOf: ValueOf<T>, isBroken: (from: number, to: number) => boolean): readonly (readonly Reading[])[] => {
  const strokes: Reading[][] = [];
  let before: number | null = null;
  for (const moment of moments) {
    const value = valueOf(moment);
    if (value === null) {
      before = null;
      continue;
    }
    const reading = { at: moment.at, value };
    const stroke = strokes.at(-1);
    if (stroke === undefined || before === null || isBroken(before, moment.at)) strokes.push([reading]);
    else stroke.push(reading);
    before = moment.at;
  }
  return strokes;
};

/** The sides of the square a chart is drawn in, which the page stretches to the room it has. */
export const CHART_SIDE = 100;

interface Drawing {
  readonly line: string;
  readonly area: string;
}

/** A line and the area under it, as the paths of an SVG, `highest` at the top. What comes and goes whole goes `inSteps`. */
export const drawnOn = (axis: TimeAxis, highest: number, strokes: readonly (readonly Reading[])[], inSteps = false): Drawing => {
  const x = (at: number): string => (placeOf(axis, at) * CHART_SIDE).toFixed(2);
  const y = (value: number): string => ((1 - heightOf(value, highest)) * CHART_SIDE).toFixed(2);
  const move = ({ at, value }: Reading): string => (inSteps ? `H${x(at)}V${y(value)}` : `L${x(at)} ${y(value)}`);
  const drawn = strokes.flatMap(([first, ...rest]) => {
    if (first === undefined) return [];
    const start = `M${x(first.at)} ${y(first.value)}`;
    // A reading on its own is a line of no length, which its round ends draw as a dot.
    if (rest.length === 0) return [{ line: `${start}h0`, area: "" }];
    const line = `${start}${rest.map(move).join("")}`;
    return [{ line, area: `${line}V${String(CHART_SIDE)}H${x(first.at)}Z` }];
  });
  return { line: drawn.map((piece) => piece.line).join(""), area: drawn.map((piece) => piece.area).join("") };
};
