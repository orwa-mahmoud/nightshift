import { API_PATHS } from "@contracts/api";
import type { PluginStatus } from "@contracts/plugin";
import type { ProjectsResponse } from "@contracts/projects";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { useQuery } from "@tanstack/react-query";

export const useProjects = () =>
  useQuery({ queryKey: QUERY_KEYS.projects, queryFn: () => getJson<ProjectsResponse>(API_PATHS.projects) });

export const usePlugin = () =>
  useQuery({ queryKey: QUERY_KEYS.plugin, queryFn: () => getJson<PluginStatus>(API_PATHS.plugin) });
