import type { NavEntry } from "@shared/nav";
import { IconUserShield } from "@tabler/icons-react";
import { DELEGATIONS_PAGE_PATHS } from "./paths";

export const delegationsNav: NavEntry = { id: "delegations", path: DELEGATIONS_PAGE_PATHS.all, icon: IconUserShield, labelKey: "delegations" };
