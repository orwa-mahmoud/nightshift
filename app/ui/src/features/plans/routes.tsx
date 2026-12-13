import type { RouteObject } from "react-router";
import { PLANS_PAGE_PATHS } from "./paths";

export const plansRoutes: RouteObject[] = [
  { path: PLANS_PAGE_PATHS.plan, lazy: async () => ({ Component: (await import("./PlanPage")).PlanPage }) },
  { path: PLANS_PAGE_PATHS.council, lazy: async () => ({ Component: (await import("./council/CouncilPage")).CouncilPage }) },
];
