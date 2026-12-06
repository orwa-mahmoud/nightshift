import type { ProjectsResponse } from "@contracts/projects";
import { API_PATHS } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";

/** Every project on the person's list. */
export const useProjects = () => useQuery({ queryKey: QUERY_KEYS.projects, queryFn: () => getJson<ProjectsResponse>(API_PATHS.projects) });
