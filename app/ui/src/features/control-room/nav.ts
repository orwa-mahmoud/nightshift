import { ALERT_LEVELS } from "@contracts/alerts";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";
import type { NavEntry } from "@shared/nav";
import { IconGauge } from "@tabler/icons-react";
import { useAlerts } from "./alerts/api";

/** The number of warnings, so that a new one shows from any page. */
const useWarnings = () => ({ count: useAlerts().data?.alerts.filter(({ level }) => level === ALERT_LEVELS.warning).length ?? 0 });

export const controlRoomNav: NavEntry = { id: "control-room", path: CONTROL_ROOM_PAGE_PATHS.all, icon: IconGauge, labelKey: "controlRoom", useIndicator: useWarnings };
