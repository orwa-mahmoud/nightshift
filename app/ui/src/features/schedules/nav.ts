import type { NavEntry } from "@shared/nav";
import { IconCalendarTime } from "@tabler/icons-react";
import { SCHEDULES_PAGE_PATHS } from "./paths";

export const schedulesNav: NavEntry = { id: "schedules", path: SCHEDULES_PAGE_PATHS.all, icon: IconCalendarTime, labelKey: "schedules" };
