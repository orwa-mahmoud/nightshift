import type { RouteObject } from "react-router";
import { DELEGATIONS_PAGE_PATHS } from "./paths";

export const delegationsRoutes: RouteObject[] = [
  { path: DELEGATIONS_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./DelegationsPage")).DelegationsPage }) },
];
