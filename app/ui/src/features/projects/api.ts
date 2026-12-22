import { API_PATHS } from "@contracts/api";
import type { PluginStatus } from "@contracts/plugin";
import type { AddProjectRequest, AddProjectResponse, FolderListing, FoundProjectsResponse, SetupRequest, SetupResponse } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { useQuery } from "@tanstack/react-query";

export const usePlugin = () =>
  useQuery({ queryKey: QUERY_KEYS.plugin, queryFn: ({ signal }) => getJson<PluginStatus>(API_PATHS.plugin, signal) });

export const useFolders = (path: string | null, wanted: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.folders(path),
    queryFn: ({ signal }) => getJson<FolderListing>(path === null ? PROJECT_PATHS.folders : `${PROJECT_PATHS.folders}?path=${encodeURIComponent(path)}`, signal),
    enabled: wanted,
  });

/** Nightshift projects the agents have worked in that the list does not hold yet. */
export const useFoundProjects = (wanted: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.foundProjects,
    queryFn: ({ signal }) => getJson<FoundProjectsResponse>(PROJECT_PATHS.found, signal),
    enabled: wanted,
  });

export const addProject = (request: AddProjectRequest) => sendJson<AddProjectResponse>(PROJECT_PATHS.add, "POST", request);

export const removeProject = (projectId: string) => sendJson<undefined>(PROJECT_PATHS.remove, "POST", { projectId });

/** Sets a listed project up by `ns setup-project`, with the choices named and the shipped value for the rest. */
export const setUpProject = (request: SetupRequest) => sendJson<SetupResponse>(PROJECT_PATHS.setup, "POST", request);
