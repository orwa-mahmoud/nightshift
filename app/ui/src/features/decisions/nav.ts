import { PROJECT_STATES } from "@contracts/projects";
import type { NavEntry } from "@shared/nav";
import { IconMessageQuestion } from "@tabler/icons-react";
import { useProjectDecisions } from "./DecisionsList";
import { DECISIONS_PAGE_PATHS } from "./paths";
import { useProjects } from "@shared/projects/use-projects";

/** The number of decisions waiting across every ready project. */
const useWaiting = () => {
  const projects = useProjects();
  const ready = (projects.data?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);
  const { decisions } = useProjectDecisions(ready);
  return { count: decisions.filter((decision) => !decision.notice && decision.status === "open").length };
};

export const decisionsNav: NavEntry = { id: "decisions", path: DECISIONS_PAGE_PATHS.all, icon: IconMessageQuestion, labelKey: "decisions", useIndicator: useWaiting };
