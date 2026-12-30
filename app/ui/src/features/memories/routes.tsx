import type { RouteObject } from "react-router";
import { MEMORIES_PAGE_PATHS } from "./paths";

export const memoriesRoutes: RouteObject[] = [
  { path: MEMORIES_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./MemoriesPage")).MemoriesPage }) },
];
