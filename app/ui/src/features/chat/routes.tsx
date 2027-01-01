import type { RouteObject } from "react-router";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";
import { SESSIONS_PAGE_PATHS } from "./paths";

/** The sessions list, a session's page, and what was said in an agent's own session, inside the frame. */
export const sessionsRoutes: RouteObject[] = [
  { path: SESSIONS_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./SessionsPage")).SessionsPage }) },
  { path: SESSIONS_PAGE_PATHS.session, lazy: async () => ({ Component: (await import("./SessionsPage")).SessionPage }) },
  { path: CONTROL_ROOM_PAGE_PATHS.session, lazy: async () => ({ Component: (await import("./ReadSessionPage")).ReadSessionPage }) },
];

/** A session in its own window, outside the frame. */
export const sessionWindowRoute: RouteObject = {
  path: SESSIONS_PAGE_PATHS.window,
  lazy: async () => ({ Component: (await import("./SessionsPage")).SessionWindow }),
};
