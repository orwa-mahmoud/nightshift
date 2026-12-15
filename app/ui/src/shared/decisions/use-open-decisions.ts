import type { DecisionsResponse } from "@contracts/plans";
import { DECISION_STATES, PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { getJson } from "../api/client";
import { fillPath } from "../api/paths";
import { projectById, useProjects } from "../projects/use-projects";
import type { ProjectDecision } from "./answer";

/** Every decision record of one project, as each screen that lists them reads it. */
export const decisionsQuery = (projectId: string) =>
  queryOptions({ queryKey: QUERY_KEYS.decisions(projectId), queryFn: ({ signal }) => getJson<DecisionsResponse>(fillPath(PLAN_PATHS.decisions, { projectId }), signal) });

/** One project's questions, the decisions that are not notices, each with the project it belongs to; `openOnly` keeps those still open. */
const useQuestions = (projectId: string, openOnly: boolean): readonly ProjectDecision[] => {
  const projects = useProjects();
  const name = projectById(projects.data, projectId)?.name ?? "";
  const decisions = useQuery(decisionsQuery(projectId));
  return useMemo(
    () =>
      (decisions.data?.decisions ?? [])
        .filter((decision) => !decision.notice && (!openOnly || decision.state === DECISION_STATES.open))
        .map((decision) => ({ ...decision, projectId, projectName: name })),
    [decisions.data, projectId, name, openOnly],
  );
};

/** One project's open decisions, each with the project it belongs to. */
export const useOpenDecisions = (projectId: string): readonly ProjectDecision[] => useQuestions(projectId, true);

/**
 * Every decision of one project that is a question, open or answered. A replay lights a decision as
 * it stood then, so one answered since still opens its own record from the floor.
 */
export const useProjectQuestions = (projectId: string): readonly ProjectDecision[] => useQuestions(projectId, false);
