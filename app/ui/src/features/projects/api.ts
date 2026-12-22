import { API_PATHS } from "@contracts/api";
import type { PluginStatus } from "@contracts/plugin";
import type { AddProjectResponse, FoundProjectsResponse, SetupRequest, SetupResponse } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { useQuery } from "@tanstack/react-query";

export const usePlugin = () =>
  useQuery({ queryKey: QUERY_KEYS.plugin, queryFn: ({ signal }) => getJson<PluginStatus>(API_PATHS.plugin, signal) });

/** Nightshift projects the agents have worked in that the list does not hold yet. */
export const useFoundProjects = (wanted: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.foundProjects,
    queryFn: ({ signal }) => getJson<FoundProjectsResponse>(PROJECT_PATHS.found, signal),
    enabled: wanted,
  });

export const addProject = (path: string) => sendJson<AddProjectResponse>(PROJECT_PATHS.add, "POST", { path });

export const removeProject = (projectId: string) => sendJson<undefined>(PROJECT_PATHS.remove, "POST", { projectId });

/** Sets a listed project up by `ns setup-project`, with the choices named and the shipped value for the rest. */
export const setUpProject = (request: SetupRequest) => sendJson<SetupResponse>(PROJECT_PATHS.setup, "POST", request);
