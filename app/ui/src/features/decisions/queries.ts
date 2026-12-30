import type { DecisionsResponse } from "@contracts/plans";
import { DECISION_QUERY, DECISION_STATES, PLAN_PATHS } from "@contracts/plans";
import type { ProjectSummary } from "@contracts/projects";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { noneNamed, titled } from "@shared/catalog/arguments";
import type { ProjectDecision } from "@shared/decisions/answer";
import { inProject } from "@shared/decisions/ask-owner";
import { useRowsAcross } from "@shared/projects/across-projects";
import { projectNames } from "@shared/project-names";
import { projectById, projectsQuery, readyProjects } from "@shared/projects/use-projects";
import { type QueryClient, queryOptions } from "@tanstack/react-query";
import { useMemo } from "react";
import { type DecisionFilters, decisionQuery } from "./filters";

export const NOTICES_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "notice" }).toString();
export const EVERY_DECISION_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "decision" }).toString();
const OPEN_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "decision", [DECISION_QUERY.state]: DECISION_STATES.open }).toString();

const projectDecisionsQuery = (projectId: string, query: string) =>
  queryOptions({ queryKey: [...QUERY_KEYS.decisions(projectId), query], queryFn: ({ signal }) => getJson<DecisionsResponse>(`${fillPath(PLAN_PATHS.decisions, { projectId })}?${query}`, signal) });

const decisionsIn = (answer: DecisionsResponse, project: ProjectSummary, projectName: string): readonly ProjectDecision[] => answer.decisions.map(inProject(project, projectName));

/** One request per project for `query`, each answer's decisions given the project they belong to. */
export const useDecisionsOf = (projectId: string | undefined, query: string) => {
  const { rows: decisions, ...read } = useRowsAcross(projectId, (id) => projectDecisionsQuery(id, query), decisionsIn);
  return { ...read, decisions };
};

/** How many decisions wait for an answer across every ready project. One filed open with its shift stays in the list, and no work waits for it. */
export const useWaitingDecisions = (): number => useDecisionsOf(undefined, OPEN_QUERY).decisions.filter((decision) => !decision.archived).length;

/** The requested project's decisions that the filters ask for, or every ready project's. */
export const useProjectDecisions = (projectId: string | undefined, filters: DecisionFilters) => {
  const listed = useDecisionsOf(projectId, decisionQuery(filters));
  // One filed open with its shift waits for nobody: it is listed under that shift, and among every state.
  const waiting = filters.state === DECISION_STATES.open && filters.shift === "";
  const decisions = useMemo(() => (waiting ? listed.decisions.filter((decision) => !decision.archived) : listed.decisions), [waiting, listed.decisions]);
  return { ...listed, decisions };
};

/** Every decision as its record stands now, in one project or, with none named, in all of them: what an action works from on any page. */
export const readDecisions = async (client: QueryClient, projectId: string): Promise<ProjectDecision[]> => {
  const listed = await client.query(projectsQuery);
  const names = projectNames(listed.projects);
  const ready = readyProjects(listed);
  const named = projectById(listed, projectId);
  const projects = ready.filter((project) => projectId === "" || project.id === named?.id);
  if (projectId !== "" && projects.length === 0) throw noneNamed("project", projectId, ready.map((project) => titled(project.id, names.get(project.id) ?? project.name)));
  const lists = await Promise.all(projects.map(async (project) => (await client.query({ ...projectDecisionsQuery(project.id, EVERY_DECISION_QUERY), staleTime: 0 })).decisions.map(inProject(project, names.get(project.id) ?? project.name))));
  return lists.flat();
};

/** One decision of a project as its record stands now; undefined when the project has none by that id. */
export const decisionOf = async (client: QueryClient, projectId: string, decisionId: string): Promise<ProjectDecision | undefined> =>
  (await readDecisions(client, projectId)).find((decision) => decision.id === decisionId);
