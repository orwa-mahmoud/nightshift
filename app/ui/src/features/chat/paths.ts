import { fillPath } from "@shared/api/paths";

export const SESSIONS_PAGE_PATHS = {
  all: "/sessions",
  session: "/sessions/:sessionId",
  /** A conversation in a window of its own, outside the frame. */
  window: "/window/sessions/:sessionId",
} as const;

export const sessionPath = (sessionId: string): string => fillPath(SESSIONS_PAGE_PATHS.session, { sessionId });
export const sessionWindowPath = (sessionId: string): string => fillPath(SESSIONS_PAGE_PATHS.window, { sessionId });
