import { agentsNav } from "@features/agents/nav";
import { catalogsNav } from "@features/catalogs/nav";
import { attestationNav } from "@features/attestation/nav";
import { charactersNav } from "@features/characters/nav";
import { decisionsNav } from "@features/decisions/nav";
import { delegationsNav } from "@features/delegations/nav";
import { healthNav } from "@features/health/nav";
import { historyNav } from "@features/history/nav";
import { projectsNav } from "@features/projects/nav";
import { schedulesNav } from "@features/schedules/nav";
import { settingsNav } from "@features/settings/nav";
import type { NavEntry } from "@shared/nav";

/** The dock's entries, in order. A feature adds its own `nav.ts` and one line here. */
export const NAV_ENTRIES: readonly NavEntry[] = [projectsNav, decisionsNav, catalogsNav, schedulesNav, historyNav, healthNav, agentsNav, charactersNav, delegationsNav, attestationNav, settingsNav];
