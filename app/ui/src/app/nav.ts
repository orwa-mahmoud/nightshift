import { projectsNav } from "@features/projects/nav";
import { settingsNav } from "@features/settings/nav";
import type { NavEntry } from "@shared/nav";

/** The dock's entries, in order. A feature adds its own `nav.ts` and one line here. */
export const NAV_ENTRIES: readonly NavEntry[] = [projectsNav, settingsNav];
