import { SECOND_MS } from "@core/time";

/** How the shift's time goes by on screen: it stands at one moment, plays on from one, or is followed as it happens. Times are in milliseconds. */
export type Timing =
  | { readonly kind: "stands"; readonly at: number }
  | { readonly kind: "plays"; readonly at: number; readonly pace: number }
  | { readonly kind: "live" };

/** The instant a part of the scene shows. The same instant always gives the same picture, so nothing is timed from a frame. */
export interface SceneClock {
  /** The moment of the shift, in milliseconds. */
  readonly at: number;
  /** How many milliseconds of the shift pass in one of the viewer's. */
  readonly pace: number;
  /** Every state is shown as it settles, with nothing moving. */
  readonly still: boolean;
}

/** The instant on screen; `now` is the person's own clock. */
export const clockAt = (timing: Timing, now: number, reducedMotion: boolean): SceneClock => {
  if (timing.kind === "live") return { at: now, pace: 1, still: reducedMotion };
  return { at: timing.at, pace: timing.kind === "plays" ? timing.pace : 1, still: reducedMotion || timing.kind === "stands" };
};

/** How much of the shift passes while something lasts `seconds` for the viewer, such as a gesture. */
export const lasting = ({ pace }: SceneClock, seconds: number): number => seconds * SECOND_MS * pace;
