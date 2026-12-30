import type { NightEvent } from "../night";
import { SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import { standingOf } from "@shared/shifts/standing";

/** Every time something is recorded, once each and in order. */
export const timesOf = (events: readonly Pick<TimelineEvent, "at">[]): readonly number[] => [...new Set(events.map((event) => Date.parse(event.at)).filter((time) => !Number.isNaN(time)))].sort((left, right) => left - right);

/** What the scene shows: the moments up to an instant, and what no moment says of the shift by then: that its own agent was gone, or that it was over. */
export interface ShownStory {
  readonly events: readonly NightEvent[];
  readonly at: number;
  readonly deserted: boolean;
  readonly finished: boolean;
}

/**
 * What no moment says of a shift, so its newest one shows it: nobody writes down that the shift's own agent died, and the
 * app finds it gone; nor that it is over when its last items were closed with no session to clock it out.
 */
export const untoldOf = (shift: ShiftDetail | undefined, isNewest: boolean): Pick<ShownStory, "deserted" | "finished"> => {
  if (shift === undefined || !isNewest) return { deserted: false, finished: false };
  return {
    deserted: shift.state === SHIFT_STATES.armed && shift.gone !== undefined,
    finished: shift.state !== SHIFT_STATES.ended && standingOf(shift) === SHIFT_STATES.ended,
  };
};
