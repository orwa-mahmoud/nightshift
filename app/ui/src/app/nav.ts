import { agentsNav } from "@features/agents/nav";
import { catalogsNav } from "@features/catalogs/nav";
import { controlRoomNav } from "@features/control-room/nav";
import { decisionsNav } from "@features/decisions/nav";
import { findingsNav } from "@features/findings/nav";
import { healthNav } from "@features/health/nav";
import { usageNav } from "@features/usage/nav";
import { projectsNav } from "@features/projects/nav";
import { schedulesNav } from "@features/schedules/nav";
import { sessionsNav } from "@features/chat/nav";
import { settingsNav } from "@features/settings/nav";
import type { NavEntry } from "@shared/nav";

/** The dock's entries, in order. A feature adds its own `nav.ts` and one line here. */
export const NAV_ENTRIES: readonly NavEntry[] = [projectsNav, controlRoomNav, sessionsNav, decisionsNav, findingsNav, catalogsNav, schedulesNav, usageNav, healthNav, agentsNav, settingsNav];
