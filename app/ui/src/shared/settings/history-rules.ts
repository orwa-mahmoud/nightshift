import type { HistoryRulesChange, HistoryRulesResponse } from "@contracts/templates";
import { TEMPLATE_PATHS } from "@contracts/templates";
import { QUERY_KEYS } from "@core/constants";
import { type QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { fillPath } from "../api/paths";
import { refreshSettings } from "./rules";

/** The setting that names the project's own history rules. */
export const HISTORY_RULES_SETTING = "archive.historyTemplatePath";

const rulesPath = (projectId: string): string => fillPath(TEMPLATE_PATHS.historyRules, { projectId });

/** The rules that say what History cleanup keeps and drops in the project, and where they come from. */
export const readHistoryRules = async (projectId: string, signal?: AbortSignal) => (await getJson<HistoryRulesResponse>(rulesPath(projectId), signal)).rules;

export const useHistoryRules = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.historyRules(projectId), queryFn: ({ signal }) => readHistoryRules(projectId, signal) });

/** Makes one change to the project's history rules; the setting that names them may change with it. */
export const changeHistoryRules = async (queryClient: QueryClient, projectId: string, change: HistoryRulesChange) => {
  const { rules } = await sendJson<HistoryRulesResponse>(rulesPath(projectId), "POST", change);
  await refreshSettings(queryClient, projectId);
  return rules;
};

export const useHistoryRulesChange = (projectId: string) => {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (change: HistoryRulesChange) => changeHistoryRules(queryClient, projectId, change) });
};
