import type { RouteObject } from "react-router";
import { RUNS_PAGE_PATHS } from "./paths";

export const runsRoutes: RouteObject[] = [
  { path: RUNS_PAGE_PATHS.run, lazy: async () => ({ Component: (await import("./RunPage")).RunPage }) },
];
