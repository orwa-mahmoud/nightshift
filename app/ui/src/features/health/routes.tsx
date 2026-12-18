import type { RouteObject } from "react-router";
import { HEALTH_PAGE_PATHS } from "./paths";

export const healthRoutes: RouteObject[] = [
  { path: HEALTH_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./HealthPage")).HealthPage }) },
];
