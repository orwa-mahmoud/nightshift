import { MORE_PAGE_PATHS } from "@shared/more-pages";
import type { NavEntry } from "@shared/nav";
import { IconSettings } from "@tabler/icons-react";
import { SETTINGS_PAGE_PATHS } from "./paths";

export const settingsNav: NavEntry = { id: "settings", path: SETTINGS_PAGE_PATHS.root, icon: IconSettings, labelKey: "settings", leadsTo: Object.values(MORE_PAGE_PATHS) };
