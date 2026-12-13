import type { NavEntry } from "@shared/nav";
import { IconBooks } from "@tabler/icons-react";
import { CATALOGS_PAGE_PATHS } from "./paths";

export const catalogsNav: NavEntry = { id: "catalogs", path: CATALOGS_PAGE_PATHS.all, icon: IconBooks, labelKey: "catalogs" };
