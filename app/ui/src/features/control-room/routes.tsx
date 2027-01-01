import type { RouteObject } from "react-router";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";

export const controlRoomRoutes: RouteObject[] = [
  { path: CONTROL_ROOM_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./ControlRoomPage")).ControlRoomPage }) },
  { path: CONTROL_ROOM_PAGE_PATHS.sessions, lazy: async () => ({ Component: (await import("./SessionsPage")).SessionsPage }) },
];
