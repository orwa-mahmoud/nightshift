import type { SessionState } from "@contracts/chat";
import { SESSION_STATES } from "@contracts/chat";

/** A session's badge colour: busy while it starts or works, quiet once it has ended. */
export const SESSION_STATE_COLORS: Readonly<Record<SessionState, string>> = {
  [SESSION_STATES.starting]: "blue",
  [SESSION_STATES.working]: "blue",
  [SESSION_STATES.idle]: "teal",
  [SESSION_STATES.ended]: "gray",
};

/** The badge colour of a conversation whose agent waits for the person. */
export const WAITS_COLOR = "orange";
