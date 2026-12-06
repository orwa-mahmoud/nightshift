import { API_PATHS } from "@contracts/api";
import type { PluginStatus } from "@contracts/plugin";
import type { AddProjectResponse, FolderListing } from "@contracts/projects";
import { PROJECT_PATHS } from "@contracts/projects";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { useQuery } from "@tanstack/react-query";

export const usePlugin = () =>
  useQuery({ queryKey: QUERY_KEYS.plugin, queryFn: () => getJson<PluginStatus>(API_PATHS.plugin) });

export const useFolders = (path: string | null, wanted: boolean) =>
  useQuery({
    queryKey: QUERY_KEYS.folders(path),
    queryFn: () => getJson<FolderListing>(`${PROJECT_PATHS.folders}${path === null ? "" : `?path=${encodeURIComponent(path)}`}`),
    enabled: wanted,
  });

export const addProject = (path: string) => sendJson<AddProjectResponse>(PROJECT_PATHS.add, "POST", { path });

export const removeProject = (projectId: string) => sendJson<undefined>(PROJECT_PATHS.remove, "POST", { projectId });
