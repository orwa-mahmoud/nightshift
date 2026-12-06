import type { NavEntry } from "@shared/nav";
import { IconSettings } from "@tabler/icons-react";
import { SETTINGS_PAGE_PATHS } from "./paths";

export const settingsNav: NavEntry = { id: "settings", path: SETTINGS_PAGE_PATHS.root, icon: IconSettings, labelKey: "settings" };
