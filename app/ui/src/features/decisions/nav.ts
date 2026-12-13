import type { NavEntry } from "@shared/nav";
import { IconMessageQuestion } from "@tabler/icons-react";
import { useWaitingDecisions } from "./DecisionsList";
import { DECISIONS_PAGE_PATHS } from "./paths";

/** The number of decisions waiting across every ready project. */
const useWaiting = () => ({ count: useWaitingDecisions() });

export const decisionsNav: NavEntry = { id: "decisions", path: DECISIONS_PAGE_PATHS.all, icon: IconMessageQuestion, labelKey: "decisions", useIndicator: useWaiting };
