import type { RuleSettingChange, RuleSettingsResponse } from "@contracts/plans";
import { ASK_OWNER_SHIFT, PLAN_PATHS, SETTINGS_PLAN } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { type QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { fillPath } from "../api/paths";

/** Where settings are shown: the project's own, a waiting plan's, or a shift's. */
export type SettingsPlace = { readonly kind: "project" } | { readonly kind: "plan"; readonly planKey: string } | { readonly kind: "shift"; readonly shiftId: string };

/** The project's own settings, which its plans and shifts start from. */
export const PROJECT_SETTINGS: SettingsPlace = { kind: "project" };

const placeKey = (place: SettingsPlace): string => {
  if (place.kind === "project") return place.kind;
  return [place.kind, place.kind === "plan" ? place.planKey : place.shiftId].join(":");
};

const settingsPath = (projectId: string, place: SettingsPlace): string => {
  const path = fillPath(PLAN_PATHS.settings, { projectId });
  if (place.kind === "plan") return `${path}?${SETTINGS_PLAN}=${encodeURIComponent(place.planKey)}`;
  if (place.kind === "shift") return `${path}?${ASK_OWNER_SHIFT}=${encodeURIComponent(place.shiftId)}`;
  return path;
};

/** Every setting at one place, with whose value each one is. */
export const useRuleSettings = (projectId: string, place: SettingsPlace) =>
  useQuery({
    queryKey: QUERY_KEYS.ruleSettings(projectId, placeKey(place)),
    queryFn: ({ signal }) => getJson<RuleSettingsResponse>(settingsPath(projectId, place), signal),
  });

/** Has all that follows a project's settings read again: its plans and shifts start from them, and they name folders of its catalogs. */
export const refreshSettings = (queryClient: QueryClient, projectId: string) =>
  Promise.all(
    [QUERY_KEYS.ruleSettingsOf(projectId), QUERY_KEYS.allCatalogs, QUERY_KEYS.plans(projectId), QUERY_KEYS.askOwnerOf(projectId), QUERY_KEYS.worktreesOf(projectId), QUERY_KEYS.shifts(projectId)].map((queryKey) =>
      queryClient.invalidateQueries({ queryKey }),
    ),
  );

/** Changes one setting at one place. A project's change reaches every plan and shift that follows it, so all of them read again. */
export const useSetRuleSetting = (projectId: string, place: SettingsPlace) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: RuleSettingChange) => sendJson<RuleSettingsResponse>(settingsPath(projectId, place), "POST", change),
    onSuccess: () => refreshSettings(queryClient, projectId),
  });
};
