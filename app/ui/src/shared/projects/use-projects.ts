import type { ProjectRecords, ProjectsResponse, ProjectSummary } from "@contracts/projects";
import { PROJECT_STATES, RECORDS_TROUBLES } from "@contracts/projects";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";
import { noneNamed, titled } from "../catalog/arguments";

export const projectsQuery = queryOptions({ queryKey: QUERY_KEYS.projects, queryFn: ({ signal }) => getJson<ProjectsResponse>(API_PATHS.projects, signal) });

/** Every project on the person's list. */
export const useProjects = () => useQuery(projectsQuery);

/** The person's home folder, from a read of the list made elsewhere; null while there is none, and with a core that does not say. */
export const useHome = (): string | null => useQuery({ ...projectsQuery, enabled: false }).data?.home ?? null;

/** The projects set up and ready to work, from a read of the list; none while it is still being read. */
export const readyProjects = (response: ProjectsResponse | undefined): ProjectSummary[] => (response?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);

/** The project `projectId` names, by its own id or by that of another of its folders, from a read of the list; undefined while it is read or when no project has that id. */
export const projectById = (response: ProjectsResponse | undefined, projectId: string): ProjectSummary | undefined => response?.projects.find((project) => project.id === projectId || project.otherIds?.includes(projectId));

/** The project an action's `projectId` names, from a read of the list; an id no project has is refused with the ones there are. */
export const requiredProject = (response: ProjectsResponse, projectId: string): ProjectSummary => {
  const project = projectById(response, projectId);
  if (project === undefined) throw noneNamed("project", projectId, response.projects.map(({ id, name }) => titled(id, name)));
  return project;
};

/** Whether `projectId` names a project that is not on the person's list, such as one they took off it; false while the list is read, and when it could not be. */
export const useIsOffList = (projectId: string | null): boolean => {
  const projects = useProjects().data;
  return projectId !== null && projects !== undefined && projectById(projects, projectId) === undefined;
};

/** Where a project keeps its records; null from a core that only names the folder, which cannot change it either. */
export const recordsOf = (project: ProjectSummary | undefined): ProjectRecords | null => {
  const records = project?.records;
  return typeof records === "object" ? records : null;
};

/** Whether a project has records whose folder a person can change. */
export const keepsRecords = (project: ProjectSummary): boolean => project.state !== PROJECT_STATES.notSetUp && recordsOf(project) !== null;

/** What a project calls its records folder; undefined from a core that does not say. */
export const recordsNameOf = (project: ProjectSummary | undefined): string | undefined => {
  const records = project?.records;
  return typeof records === "string" ? records : records?.name;
};

/** What the project `projectId` calls its records folder; undefined while the list is read, when no project has that id, or when the core does not say. */
export const useRecordsName = (projectId: string): string | undefined => recordsNameOf(projectById(useProjects().data, projectId));

/** Whether a project waits to be set up: it has no records yet, or the folder chosen for them is not there and no other holds them. */
export const isToSetUp = (project: ProjectSummary): boolean => {
  if (project.state === PROJECT_STATES.notSetUp) return true;
  const records = recordsOf(project);
  return records?.trouble?.kind === RECORDS_TROUBLES.gone && records.trouble.left === null && records.before.length === 0;
};
