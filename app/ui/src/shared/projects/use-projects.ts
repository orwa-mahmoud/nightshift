import type { ProjectsResponse, ProjectSummary } from "@contracts/projects";
import { PROJECT_STATES } from "@contracts/projects";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";

/** Every project on the person's list. */
export const useProjects = () => useQuery({ queryKey: QUERY_KEYS.projects, queryFn: ({ signal }) => getJson<ProjectsResponse>(API_PATHS.projects, signal) });

/** The projects set up and ready to work, from a read of the list; none while it is still being read. */
export const readyProjects = (response: ProjectsResponse | undefined): ProjectSummary[] => (response?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);

/** The project `projectId` names, from a read of the list; undefined while it is read or when no project has that id. */
export const projectById = (response: ProjectsResponse | undefined, projectId: string): ProjectSummary | undefined => response?.projects.find((project) => project.id === projectId);
