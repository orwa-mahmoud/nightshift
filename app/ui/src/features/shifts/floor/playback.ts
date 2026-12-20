import { TIMELINE_KINDS, type TimelineEvent } from "@contracts/timeline";
import { SECOND_MS } from "@core/time";
import { countBy } from "./scene/timing";

/** How fast a shift plays: how much quicker than its ordinary walk everyone moves. */
export const SPEEDS = { slow: 0.6, normal: 1, fast: 3 } as const;
export type Speed = keyof typeof SPEEDS;

/** The time between two moments on screen, whatever it was in the shift: long waits are cut short, and a burst can be followed. */
const SHORTEST_MS = 0.9 * SECOND_MS;
const LONGEST_MS = 2.6 * SECOND_MS;
/** A gap this long or longer takes the longest. */
const LONG_GAP_MS = 60 * 60 * SECOND_MS;

/** How many milliseconds of the shift pass in one of the viewer's on the way to the next moment; 1 once there is none. */
export const paceOf = (times: readonly number[], from: number, speed: Speed): number => {
  const passed = countBy(times, from);
  const next = times[passed];
  if (next === undefined) return 1;
  const gap = next - (times[passed - 1] ?? from);
  const lasts = SHORTEST_MS + (LONGEST_MS - SHORTEST_MS) * Math.sqrt(Math.min(1, gap / LONG_GAP_MS));
  return (gap * SPEEDS[speed]) / lasts;
};

/**
 * Where playback stands `passed` milliseconds after `from`. It runs from one moment to the next and
 * never past it, so the floor can act each one out before the next begins.
 */
export const playOn = (times: readonly number[], from: number, passed: number, speed: Speed): number => {
  const next = times[countBy(times, from)];
  return next === undefined ? from : Math.min(next, from + passed * paceOf(times, from, speed));
};

/** Replay neighbouring returns together for the duration of a walk to the desk.
 * The cursor still reaches each recorded moment on manual seek. Other events split a group. */
const RETURN_WINDOW_MS = 2 * SECOND_MS;
export const playbackTimes = (events: readonly TimelineEvent[]): number[] => {
  const batches = new Map<number, boolean>();
  for (const event of events) {
    const time = Date.parse(event.at);
    const delivery = event.kind === TIMELINE_KINDS.agentEnded && !event.failed;
    batches.set(time, delivery && batches.get(time) !== false);
  }
  const times: number[] = [];
  let firstReturn: number | undefined;
  for (const time of [...batches.keys()].sort((a, b) => a - b)) {
    if (!batches.get(time)) firstReturn = undefined;
    else if (firstReturn !== undefined && time - firstReturn <= RETURN_WINDOW_MS) {
      times[times.length - 1] = time;
      continue;
    } else firstReturn = time;
    times.push(time);
  }
  return times;
};
