import type { NavEntry } from "@shared/nav";
import { IconStethoscope } from "@tabler/icons-react";
import { HEALTH_PAGE_PATHS } from "./paths";

export const healthNav: NavEntry = { id: "health", path: HEALTH_PAGE_PATHS.all, icon: IconStethoscope, labelKey: "health" };
