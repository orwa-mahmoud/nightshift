import type { RouteObject } from "react-router";
import { HISTORY_PAGE_PATHS } from "./paths";

export const historyRoutes: RouteObject[] = [
  { path: HISTORY_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./HistoryPage")).HistoryPage }) },
];
