import type { ProjectsResponse, ProjectSummary } from "@contracts/projects";
import { PROJECT_STATES } from "@contracts/projects";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { queryOptions, useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";

export const projectsQuery = queryOptions({ queryKey: QUERY_KEYS.projects, queryFn: ({ signal }) => getJson<ProjectsResponse>(API_PATHS.projects, signal) });

/** Every project on the person's list. */
export const useProjects = () => useQuery(projectsQuery);

/** The projects set up and ready to work, from a read of the list; none while it is still being read. */
export const readyProjects = (response: ProjectsResponse | undefined): ProjectSummary[] => (response?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);

/** The project `projectId` names, from a read of the list; undefined while it is read or when no project has that id. */
export const projectById = (response: ProjectsResponse | undefined, projectId: string): ProjectSummary | undefined => response?.projects.find((project) => project.id === projectId);

/** What the project `projectId` calls its records folder; undefined while the list is read or when no project has that id. */
export const useRecordsName = (projectId: string): string | undefined => projectById(useProjects().data, projectId)?.records;
