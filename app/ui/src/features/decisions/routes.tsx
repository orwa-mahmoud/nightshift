import type { RouteObject } from "react-router";
import { DECISIONS_PAGE_PATHS } from "./paths";

export const decisionsRoutes: RouteObject[] = [
  { path: DECISIONS_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./DecisionsPage")).DecisionsPage }) },
  { path: DECISIONS_PAGE_PATHS.oneByOne, lazy: async () => ({ Component: (await import("./OneByOnePage")).OneByOnePage }) },
];
