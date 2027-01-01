import { fillPath } from "@shared/api/paths";

export const CONTROL_ROOM_PAGE_PATHS = {
  all: "/control-room",
  /** Every session the agents keep on the disk. */
  sessions: "/control-room/sessions",
  /** One of them, read. */
  session: "/control-room/sessions/:agent/:sessionId",
} as const;

/** The link to what was said in the session `id` of `agent`. */
export const agentSessionPath = (agent: string, id: string): string => fillPath(CONTROL_ROOM_PAGE_PATHS.session, { agent, sessionId: id });
