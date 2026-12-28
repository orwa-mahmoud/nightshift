import type { DecisionsResponse } from "@contracts/plans";
import { DECISION_QUERY, DECISION_STATES, PLAN_PATHS } from "@contracts/plans";
import type { ProjectSummary } from "@contracts/projects";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { noneNamed, titled } from "@shared/catalog/arguments";
import type { ProjectDecision } from "@shared/decisions/answer";
import { projectNames, useProjectNames } from "@shared/project-names";
import { projectById, projectsQuery, readyProjects, useProjects } from "@shared/projects/use-projects";
import { type QueryClient, queryOptions, useQueries } from "@tanstack/react-query";
import { type DecisionFilters, decisionQuery } from "./filters";

export const NOTICES_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "notice" }).toString();
export const EVERY_DECISION_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "decision" }).toString();
const OPEN_QUERY = new URLSearchParams({ [DECISION_QUERY.kind]: "decision", [DECISION_QUERY.state]: DECISION_STATES.open }).toString();

const projectDecisionsQuery = (projectId: string, query: string) =>
  queryOptions({ queryKey: [...QUERY_KEYS.decisions(projectId), query], queryFn: ({ signal }) => getJson<DecisionsResponse>(`${fillPath(PLAN_PATHS.decisions, { projectId })}?${query}`, signal) });

/** A project's decisions, each with the project it belongs to, by what `names` calls it. */
const ofProject = (project: ProjectSummary, names: ReadonlyMap<string, string>, response: DecisionsResponse): ProjectDecision[] =>
  response.decisions.map((decision) => ({ ...decision, projectId: project.id, projectName: names.get(project.id) ?? project.name }));

/** One request per project for `query`, each answer's decisions given the project they belong to. */
export const useDecisionsOf = (projectId: string | undefined, query: string) => {
  const list = useProjects();
  const names = useProjectNames();
  const projects = projectId === undefined ? readyProjects(list.data) : [projectById(list.data, projectId)].filter((project) => project !== undefined);
  const results = useQueries({ queries: projects.map((project) => projectDecisionsQuery(project.id, query)) });
  const decisions: ProjectDecision[] = results.flatMap((result, index) => {
    const project = projects[index];
    return project === undefined || result.data === undefined ? [] : ofProject(project, names, result.data);
  });
  const failed = results.filter((result) => result.isError);
  return {
    decisions,
    projects,
    /** Every project's decisions are here as they stand now. */
    isRead: list.isSuccess && !list.isFetching && results.every((result) => result.isSuccess && !result.isFetching),
    isPending: list.isPending || results.some((result) => result.isPending),
    error: list.error ?? (failed.length === results.length ? failed[0]?.error : null) ?? null,
    /** The projects that could not be read while others could, by name. */
    unread: failed.length === results.length ? [] : projects.filter((_, index) => results[index]?.isError === true).map((project) => names.get(project.id) ?? project.name),
    hasData: list.data !== undefined && (results.length === 0 || results.some((result) => result.data !== undefined)),
    refetch: () => {
      if (list.error !== null) void list.refetch();
      for (const result of results) {
        if (result.error !== null) void result.refetch();
      }
    },
  };
};

/** How many decisions wait for an answer across every ready project. One filed open with its shift stays in the list, and no work waits for it. */
export const useWaitingDecisions = (): number => useDecisionsOf(undefined, OPEN_QUERY).decisions.filter((decision) => !decision.archived).length;

/** The requested project's decisions that the filters ask for, or every ready project's. */
export const useProjectDecisions = (projectId: string | undefined, filters: DecisionFilters) => {
  const listed = useDecisionsOf(projectId, decisionQuery(filters));
  // One filed open with its shift waits for nobody: it is listed under that shift, and among every state.
  const waiting = filters.state === DECISION_STATES.open && filters.shift === "";
  return waiting ? { ...listed, decisions: listed.decisions.filter((decision) => !decision.archived) } : listed;
};

/** Every decision as its record stands now, in one project or, with none named, in all of them: what an action works from on any page. */
export const readDecisions = async (client: QueryClient, projectId: string): Promise<ProjectDecision[]> => {
  const listed = await client.query(projectsQuery);
  const names = projectNames(listed.projects);
  const ready = readyProjects(listed);
  const named = projectById(listed, projectId);
  const projects = ready.filter((project) => projectId === "" || project.id === named?.id);
  if (projectId !== "" && projects.length === 0) throw noneNamed("project", projectId, ready.map((project) => titled(project.id, names.get(project.id) ?? project.name)));
  const lists = await Promise.all(projects.map(async (project) => ofProject(project, names, await client.query({ ...projectDecisionsQuery(project.id, EVERY_DECISION_QUERY), staleTime: 0 }))));
  return lists.flat();
};

/** One decision of a project as its record stands now; undefined when the project has none by that id. */
export const decisionOf = async (client: QueryClient, projectId: string, decisionId: string): Promise<ProjectDecision | undefined> =>
  (await readDecisions(client, projectId)).find((decision) => decision.id === decisionId);
