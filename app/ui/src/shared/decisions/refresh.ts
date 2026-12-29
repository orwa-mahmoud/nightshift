import { QUERY_KEYS } from "@core/constants";
import type { QueryClient } from "@tanstack/react-query";

/** Reads again everything an answered decision shows in: the decisions, the shifts and the projects that count them, and the plans and drafts an answer adds to. */
export const refreshDecisions = (client: QueryClient, projectId: string) =>
  Promise.all([QUERY_KEYS.decisions(projectId), QUERY_KEYS.shifts(projectId), QUERY_KEYS.plans(projectId), QUERY_KEYS.drafts(projectId), QUERY_KEYS.projectsOverview].map((queryKey) => client.invalidateQueries({ queryKey })));
