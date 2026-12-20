import { FORMER_SHIFT_PATH } from "@shared/project-tabs";
import type { RouteObject } from "react-router";
import { FormerAddress } from "./FormerAddress";
import { SHIFTS_PAGE_PATHS } from "./paths";

export const shiftsRoutes: RouteObject[] = [
  { path: SHIFTS_PAGE_PATHS.shift, lazy: async () => ({ Component: (await import("./ShiftPage")).ShiftPage }) },
  // The floor's 3D code loads only when someone opens it.
  { path: SHIFTS_PAGE_PATHS.floor, lazy: async () => ({ Component: (await import("./floor/FloorPage")).FloorPage }) },
  { path: FORMER_SHIFT_PATH, element: <FormerAddress /> },
];
