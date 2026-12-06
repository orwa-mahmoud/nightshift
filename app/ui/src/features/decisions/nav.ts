import type { ProjectsResponse } from "@contracts/projects";
import { PROJECT_STATES } from "@contracts/projects";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import type { NavEntry } from "@shared/nav";
import { IconMessageQuestion } from "@tabler/icons-react";
import { useQuery } from "@tanstack/react-query";
import { useProjectDecisions } from "./DecisionsList";
import { DECISIONS_PAGE_PATHS } from "./paths";

/** The number of decisions waiting across every ready project. */
const useWaiting = () => {
  const projects = useQuery({ queryKey: QUERY_KEYS.projects, queryFn: () => getJson<ProjectsResponse>(API_PATHS.projects) });
  const ready = (projects.data?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);
  const { decisions } = useProjectDecisions(ready);
  return { count: decisions.filter((decision) => !decision.notice && decision.status === "open").length };
};

export const decisionsNav: NavEntry = { id: "decisions", path: DECISIONS_PAGE_PATHS.all, icon: IconMessageQuestion, labelKey: "decisions", useIndicator: useWaiting };
