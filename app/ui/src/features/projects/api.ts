import { API_PATHS } from "@contracts/api";
import type { PluginStatus } from "@contracts/plugin";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { useQuery } from "@tanstack/react-query";

export const usePlugin = () =>
  useQuery({ queryKey: QUERY_KEYS.plugin, queryFn: () => getJson<PluginStatus>(API_PATHS.plugin) });
