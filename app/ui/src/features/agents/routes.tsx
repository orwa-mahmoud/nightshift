import type { RouteObject } from "react-router";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";

export const agentsRoutes: RouteObject[] = [
  { path: AGENTS_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./AgentsPage")).AgentsPage }) },
];
