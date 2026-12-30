import type { RouteObject } from "react-router";
import { FINDINGS_PAGE_PATHS } from "./paths";

export const findingsRoutes: RouteObject[] = [
  { path: FINDINGS_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./FindingsPage")).FindingsPage }) },
];
