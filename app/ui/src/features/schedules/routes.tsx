import type { RouteObject } from "react-router";
import { SCHEDULES_PAGE_PATHS } from "@shared/schedules/paths";

export const schedulesRoutes: RouteObject[] = [
  { path: SCHEDULES_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./SchedulesPage")).SchedulesPage }) },
];
