import type { NavEntry } from "@shared/nav";
import { IconHistory } from "@tabler/icons-react";
import { HISTORY_PAGE_PATHS } from "./paths";

export const historyNav: NavEntry = { id: "history", path: HISTORY_PAGE_PATHS.all, icon: IconHistory, labelKey: "history" };
