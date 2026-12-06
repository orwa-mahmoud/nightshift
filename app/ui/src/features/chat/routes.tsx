import type { RouteObject } from "react-router";
import { SESSIONS_PAGE_PATHS } from "./paths";

/** The sessions list and a session's page, inside the frame. */
export const sessionsRoutes: RouteObject[] = [
  { path: SESSIONS_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./SessionsPage")).SessionsPage }) },
  { path: SESSIONS_PAGE_PATHS.session, lazy: async () => ({ Component: (await import("./SessionsPage")).SessionPage }) },
];

/** A session in its own window, outside the frame. */
export const sessionWindowRoute: RouteObject = {
  path: SESSIONS_PAGE_PATHS.window,
  lazy: async () => ({ Component: (await import("./SessionsPage")).SessionWindow }),
};
