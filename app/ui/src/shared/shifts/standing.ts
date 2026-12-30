import type { ShiftState, ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";
import type { LeaveReason } from "@contracts/timeline";

/** A shift filed with items left: it is over, and it did not finish. */
export const UNFINISHED = "unfinished";

/** A shift that is meant to run while the agent that works it is gone. */
export const GONE = "gone";

/** A shift that was told to stop while somebody still works on it. */
export const STOPPING = "stopping";

/** How a shift stands, as a person reads it. */
export type Standing = ShiftState | typeof UNFINISHED | typeof GONE | typeof STOPPING;

/** What says how a shift stands: where it is, its state and its role. */
type Stood = Pick<ShiftSummary, "place" | "state" | "role" | "stopping">;
/** The same, with how much of its list is done. */
type Counted = Stood & Pick<ShiftSummary, "open" | "ticked" | "stopped">;

/** Whether somebody still works on a shift that was told to stop. */
export const isStopping = (shift: Pick<ShiftSummary, "stopping">): boolean => shift.stopping !== undefined;

const isIdle = (shift: Counted): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.notArmed && shift.open > 0;

/** Whether a shift was worked and nothing runs it any more, as after a reset: Resume goes on with it as with a paused one. */
export const isSetBack = (shift: Counted): boolean => isIdle(shift) && shift.ticked > 0;

/** Whether a shift's items are all done while no run of it is on record, as when they were ticked by hand: it is over, whatever is not known of it. */
export const isDoneUnrecorded = (shift: Counted): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.state === SHIFT_STATES.notArmed && shift.open === 0 && shift.ticked > 0;

/** Whether a shift was stopped with every item of it done. */
const isStoppedDone = (shift: Counted): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.stopped && shift.open === 0 && shift.stopped === 0 && shift.ticked > 0;

/** Whether no item of a shift is open any more while nobody ended it: its session never clocked out, or its items were closed without one. It is archived once it is stopped. */
export const isUnended = (shift: Counted): boolean =>
  shift.role === AGENT_ROLES.coordinator &&
  shift.place === SHIFT_PLACES.live &&
  (shift.state === SHIFT_STATES.armed || shift.state === SHIFT_STATES.notArmed) &&
  shift.open === 0 &&
  shift.ticked + shift.stopped > 0;

export const standingOf = (shift: Counted & Pick<ShiftSummary, "gone">): Standing => {
  if (shift.gone !== undefined) return GONE;
  if (isStopping(shift)) return STOPPING;
  if (isDoneUnrecorded(shift) || isStoppedDone(shift)) return SHIFT_STATES.ended;
  if (isSetBack(shift)) return SHIFT_STATES.stopped;
  return shift.place === SHIFT_PLACES.filed && shift.state === SHIFT_STATES.stopped ? UNFINISHED : shift.state;
};

/** The words key of a standing: an agent works, ends, is stopped or left for a reason, while a shift runs, pauses or finishes. */
export const standingKey = (shift: Counted & Pick<ShiftSummary, "gone">): `state.${Standing}` | `agentState.${ShiftState | typeof STOPPING}` | `floor.left.${LeaveReason}` => {
  if (shift.role === AGENT_ROLES.coordinator) return `state.${standingOf(shift)}`;
  if (shift.gone !== undefined) return `floor.left.${shift.gone}`;
  return `agentState.${isStopping(shift) ? STOPPING : shift.state}`;
};

export const STANDING_COLOURS: Readonly<Record<Standing, string>> = {
  [SHIFT_STATES.armed]: "teal",
  [STOPPING]: "yellow",
  [SHIFT_STATES.stopped]: "orange",
  [SHIFT_STATES.ended]: "gray",
  [SHIFT_STATES.notArmed]: "gray",
  [UNFINISHED]: "orange",
  [GONE]: "red",
};

/** What asks for a person's eye first: the shifts at work, those whose agent is gone and those that are stopping, then the paused ones, those that wait to start, and the finished. */
const PLACES_IN_LIST: Readonly<Record<Standing, number>> = { [SHIFT_STATES.armed]: 0, [GONE]: 0, [STOPPING]: 0, [SHIFT_STATES.stopped]: 1, [SHIFT_STATES.notArmed]: 2, [SHIFT_STATES.ended]: 3, [UNFINISHED]: 3 };

export const placeInList = (shift: Parameters<typeof standingOf>[0]): number => PLACES_IN_LIST[standingOf(shift)];

/** Every way a shift that is not filed can stand, in the order a list shows them. */
export const LIVE_STANDINGS: readonly Standing[] = [SHIFT_STATES.armed, GONE, STOPPING, SHIFT_STATES.stopped, SHIFT_STATES.notArmed, SHIFT_STATES.ended];

/** Whether a shift never started and has items to do, as after a start whose agent did not come up. */
export const isUnstarted = (shift: Counted): boolean => isIdle(shift) && shift.ticked === 0;

/** Whether every item of a shift is done and evidence it owes can still be added: nobody ended it for good, and Resume goes on with it. */
export const owesEvidence = (shift: Pick<ShiftSummary, "state" | "evidenceMissing" | "stopping">): boolean => shift.evidenceMissing !== undefined && !isStopping(shift) && shift.state !== SHIFT_STATES.ended;

/** Whether a shift is paused: it left its work with items to do, and Resume goes on with it. */
export const isPaused = (shift: Counted): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.stopped && !isStopping(shift) && !isStoppedDone(shift);

/** Whether a shift is over: it is finished, or it is archived. */
export const isOver = (shift: Counted & Pick<ShiftSummary, "archive" | "gone">): boolean => shift.archive !== null || standingOf(shift) === SHIFT_STATES.ended;

/** Whether a shift can be archived where it stands: a live shift that finished, or one that is paused, once everyone has left it. */
export const isArchivable = (shift: Stood): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.live && !isStopping(shift) && (shift.state === SHIFT_STATES.ended || shift.state === SHIFT_STATES.stopped);
