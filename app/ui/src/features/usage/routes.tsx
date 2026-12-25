import type { RouteObject } from "react-router";
import { FormerAddress } from "./FormerAddress";
import { FORMER_USAGE_PAGE_PATH, USAGE_PAGE_PATHS } from "./paths";

export const usageRoutes: RouteObject[] = [
  { path: USAGE_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./UsagePage")).UsagePage }) },
  { path: FORMER_USAGE_PAGE_PATH, element: <FormerAddress /> },
];
