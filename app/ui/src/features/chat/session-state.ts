import type { ChatSessionSummary, SessionState } from "@contracts/chat";
import { SESSION_STATES } from "@contracts/chat";

/** A session's badge colour: busy while it starts or works, quiet once it has ended. */
export const SESSION_STATE_COLORS: Readonly<Record<SessionState, string>> = {
  [SESSION_STATES.starting]: "blue",
  [SESSION_STATES.working]: "blue",
  [SESSION_STATES.idle]: "teal",
  [SESSION_STATES.ended]: "gray",
};

/** Whether a conversation's agent is at work on a reply, or on its way to one. */
export const isAnswering = (session: Pick<ChatSessionSummary, "state"> | null): boolean => session?.state === SESSION_STATES.working || session?.state === SESSION_STATES.starting;
