import type { ShiftState, ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_PLACES, SHIFT_STATES } from "@contracts/shifts";

/** A shift filed with items left: it is over, and it did not finish. */
export const UNFINISHED = "unfinished";

/** How a shift stands, as a person reads it. */
export type Standing = ShiftState | typeof UNFINISHED;

export const standingOf = (shift: Pick<ShiftSummary, "place" | "state">): Standing =>
  shift.place === SHIFT_PLACES.filed && shift.state === SHIFT_STATES.stopped ? UNFINISHED : shift.state;

/** The words key of a standing: an agent works, ends or is stopped, while a shift runs, pauses or finishes. */
export const standingKey = (shift: Pick<ShiftSummary, "place" | "state" | "role">): `state.${Standing}` | `agentState.${ShiftState}` =>
  shift.role === AGENT_ROLES.coordinator ? `state.${standingOf(shift)}` : `agentState.${shift.state}`;

export const STANDING_COLOURS: Readonly<Record<Standing, string>> = {
  [SHIFT_STATES.armed]: "teal",
  [SHIFT_STATES.stopped]: "orange",
  [SHIFT_STATES.ended]: "gray",
  [SHIFT_STATES.notArmed]: "gray",
  [UNFINISHED]: "orange",
};

/** Whether a shift is paused: it left its work with items to do, and Resume goes on with it. */
export const isPaused = (shift: Pick<ShiftSummary, "place" | "state" | "role">): boolean =>
  shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.live && shift.state === SHIFT_STATES.stopped;
