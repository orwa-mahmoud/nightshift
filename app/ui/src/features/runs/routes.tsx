import type { RouteObject } from "react-router";
import { RUNS_PAGE_PATHS } from "./paths";

export const runsRoutes: RouteObject[] = [
  { path: RUNS_PAGE_PATHS.run, lazy: async () => ({ Component: (await import("./RunPage")).RunPage }) },
  // The floor's 3D code loads only when someone opens it.
  { path: RUNS_PAGE_PATHS.floor, lazy: async () => ({ Component: (await import("./floor/FloorPage")).FloorPage }) },
];
