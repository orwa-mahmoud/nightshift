import type { NavEntry } from "@shared/nav";
import { IconMessages } from "@tabler/icons-react";
import { SESSIONS_PAGE_PATHS } from "./paths";

export const sessionsNav: NavEntry = { id: "sessions", path: SESSIONS_PAGE_PATHS.all, icon: IconMessages, labelKey: "sessions" };
