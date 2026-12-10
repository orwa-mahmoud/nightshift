import type { NavEntry } from "@shared/nav";
import { IconMessageQuestion } from "@tabler/icons-react";
import { DECISION_OPEN } from "@shared/decisions/answer";
import { useProjectDecisions } from "./DecisionsList";
import { DECISIONS_PAGE_PATHS } from "./paths";

/** The number of decisions waiting across every ready project. */
const useWaiting = () => {
  const { decisions } = useProjectDecisions();
  return { count: decisions.filter((decision) => !decision.notice && decision.status === DECISION_OPEN).length };
};

export const decisionsNav: NavEntry = { id: "decisions", path: DECISIONS_PAGE_PATHS.all, icon: IconMessageQuestion, labelKey: "decisions", useIndicator: useWaiting };
