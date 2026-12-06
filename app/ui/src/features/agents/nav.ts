import type { NavEntry } from "@shared/nav";
import { IconPlugConnected } from "@tabler/icons-react";
import { AGENTS_PAGE_PATHS } from "./paths";

export const agentsNav: NavEntry = { id: "agents", path: AGENTS_PAGE_PATHS.all, icon: IconPlugConnected, labelKey: "agents" };
