import type { NavEntry } from "@shared/nav";
import { IconGauge } from "@tabler/icons-react";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";

export const controlRoomNav: NavEntry = { id: "control-room", path: CONTROL_ROOM_PAGE_PATHS.all, icon: IconGauge, labelKey: "controlRoom" };
