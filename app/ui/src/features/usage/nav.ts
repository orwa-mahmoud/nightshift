import type { NavEntry } from "@shared/nav";
import { IconChartBar } from "@tabler/icons-react";
import { FORMER_USAGE_PAGE_PATH, USAGE_PAGE_PATHS } from "./paths";

export const usageNav: NavEntry = { id: "usage", path: USAGE_PAGE_PATHS.all, icon: IconChartBar, labelKey: "usage", leadsTo: [FORMER_USAGE_PAGE_PATH] };
