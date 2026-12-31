import type { NavEntry } from "@shared/nav";
import { IconBug } from "@tabler/icons-react";
import { useFindingsOf } from "@shared/findings/api";
import { FINDINGS_PAGE_PATHS } from "./paths";

/** The number of findings open across every ready project. */
const useOpen = () => ({ count: useFindingsOf(undefined).findings.length });

export const findingsNav: NavEntry = { id: "findings", path: FINDINGS_PAGE_PATHS.all, icon: IconBug, labelKey: "findings", useIndicator: useOpen };
