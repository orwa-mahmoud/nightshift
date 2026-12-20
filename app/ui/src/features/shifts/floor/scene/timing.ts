import { SECOND_MS } from "@core/time";

/**
 * How the shift's time goes by on screen: it stands at one moment, plays on from one, or is followed as
 * it happens. `until` is the last instant before the next thing recorded, so what belongs to one moment
 * never runs into another. Times are in milliseconds.
 */
export type Timing =
  | { readonly kind: "stands"; readonly at: number; readonly until: number }
  | { readonly kind: "plays"; readonly at: number; readonly until: number; readonly pace: number; /** Every time something is recorded, in order. */ readonly times: readonly number[] }
  | { readonly kind: "live" };

/** How long a moment goes on for the viewer after it is reached, so that what it began is seen to its end: the longest gesture, a presentation, and its way back. */
export const RUN_ON_MS = 8 * SECOND_MS;
/** The longest a clock that plays goes on by itself before it is put somewhere again. */
export const TICK_MS = 100;

/** The instant a part of the scene shows. The same instant always gives the same picture, so nothing is timed from a frame. */
export interface SceneClock {
  /** The moment of the shift, in milliseconds. */
  readonly at: number;
  /** How many milliseconds of the shift pass in one of the viewer's. */
  readonly pace: number;
  /** Every state is shown as it settles, with nothing moving. */
  readonly still: boolean;
}

/** The person's own clock, and how many of its milliseconds have gone by since the shift's time was put where it is. */
export interface Viewer {
  readonly now: number;
  readonly passed: number;
  readonly reducedMotion: boolean;
}

/** The instant on screen. A time that stands runs on to the end of what its moment began, the last one recorded too, and is still from then on. */
export const clockAt = (timing: Timing, { now, passed, reducedMotion }: Viewer): SceneClock => {
  if (timing.kind === "live") return { at: now, pace: 1, still: reducedMotion };
  const { at, until } = timing;
  if (timing.kind === "plays") return { at: reducedMotion ? at : Math.max(at, Math.min(until, at + Math.min(TICK_MS, passed) * timing.pace)), pace: timing.pace, still: reducedMotion };
  const ran = reducedMotion ? RUN_ON_MS : Math.min(RUN_ON_MS, passed);
  return { at: Math.max(at, Math.min(until, at + ran)), pace: 1, still: ran >= RUN_ON_MS };
};

/** How much of the shift passes while something lasts `seconds` for the viewer, such as a gesture. */
export const lasting = ({ pace }: SceneClock, seconds: number): number => seconds * SECOND_MS * pace;

/** How many of `times`, which are in order, have come by `at`. A long shift has thousands, and this is asked with every frame. */
export const countBy = (times: readonly number[], at: number): number => {
  let [from, to] = [0, times.length];
  while (from < to) {
    const middle = (from + to) >> 1;
    if ((times[middle] ?? Infinity) <= at) from = middle + 1;
    else to = middle;
  }
  return from;
};

/** The last instant before the next of `times`, which are in order; without end once there is none. */
export const untilNext = (times: readonly number[], at: number): number => (times[countBy(times, at)] ?? Infinity) - 1;
