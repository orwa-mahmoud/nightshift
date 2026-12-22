import type { ShiftState, ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import type { LeaveReason } from "@contracts/timeline";

/** A shift filed with items left: it is over, and it did not finish. */
export const UNFINISHED = "unfinished";

/** A shift that is meant to run while the agent that works it is gone. */
export const GONE = "gone";

/** How a shift stands, as a person reads it. */
export type Standing = ShiftState | typeof UNFINISHED | typeof GONE;

/** What says how a shift stands: where it is, its state and its role. */
type Stood = Pick<ShiftSummary, "place" | "state" | "role">;
/** The same, with how much of its list is done. */
type Counted = Stood & Pick<ShiftSummary, "open" | "ticked">;

const isIdle = (shift: Counted): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.notArmed && shift.open > 0;

/** Whether a shift was worked and nothing runs it any more, as after a reset: Resume goes on with it as with a paused one. */
export const isSetBack = (shift: Counted): boolean => isIdle(shift) && shift.ticked > 0;

/** Whether a shift's items are all done while no run of it is on record, as when they were ticked by hand: it is over, whatever is not known of it. */
export const isDoneUnrecorded = (shift: Counted): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.state === SHIFT_STATES.notArmed && shift.open === 0 && shift.ticked > 0;

export const standingOf = (shift: Counted & Pick<ShiftSummary, "gone">): Standing => {
  if (shift.gone !== undefined) return GONE;
  if (isDoneUnrecorded(shift)) return SHIFT_STATES.ended;
  if (isSetBack(shift)) return SHIFT_STATES.stopped;
  return shift.place === SHIFT_PLACES.filed && shift.state === SHIFT_STATES.stopped ? UNFINISHED : shift.state;
};

/** The words key of a standing: an agent works, ends, is stopped or left for a reason, while a shift runs, pauses or finishes. */
export const standingKey = (shift: Counted & Pick<ShiftSummary, "gone">): `state.${Standing}` | `agentState.${ShiftState}` | `floor.left.${LeaveReason}` => {
  if (shift.role === AGENT_ROLES.coordinator) return `state.${standingOf(shift)}`;
  return shift.gone === undefined ? `agentState.${shift.state}` : `floor.left.${shift.gone}`;
};

export const STANDING_COLOURS: Readonly<Record<Standing, string>> = {
  [SHIFT_STATES.armed]: "teal",
  [SHIFT_STATES.stopped]: "orange",
  [SHIFT_STATES.ended]: "gray",
  [SHIFT_STATES.notArmed]: "gray",
  [UNFINISHED]: "orange",
  [GONE]: "red",
};

/** Whether a shift never started and has items to do, as after a start whose agent did not come up. */
export const isUnstarted = (shift: Counted): boolean => isIdle(shift) && shift.ticked === 0;

/** Whether a shift is paused: it left its work with items to do, and Resume goes on with it. */
export const isPaused = (shift: Stood): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.stopped;

/** Whether a shift is over: it ended, or it is archived. */
export const isOver = (shift: Pick<ShiftSummary, "archive" | "state">): boolean => shift.archive !== null || shift.state === SHIFT_STATES.ended;

/** Whether a shift can be archived where it stands: a live shift that finished, or one that is paused. */
export const isArchivable = (shift: Stood): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.live && (shift.state === SHIFT_STATES.ended || shift.state === SHIFT_STATES.stopped);
