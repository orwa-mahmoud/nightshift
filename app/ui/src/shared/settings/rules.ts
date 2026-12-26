import type { PermissionsResponse, RuleSettingChange, RuleSettingsResponse } from "@contracts/plans";
import { ASK_OWNER_SHIFT, PERMISSIONS_PROFILE, PERMISSIONS_SETTINGS, PLAN_PATHS, SETTINGS_PLAN } from "@contracts/plans";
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

const placeQuery = (place: SettingsPlace): Readonly<Record<string, string>> => {
  if (place.kind === "plan") return { [SETTINGS_PLAN]: place.planKey };
  return place.kind === "shift" ? { [ASK_OWNER_SHIFT]: place.shiftId } : {};
};

const withQuery = (path: string, query: Readonly<Record<string, string>>): string => {
  const asked = new URLSearchParams(query).toString();
  return asked === "" ? path : `${path}?${asked}`;
};

const settingsPath = (projectId: string, place: SettingsPlace): string => withQuery(fillPath(PLAN_PATHS.settings, { projectId }), placeQuery(place));

/** Every setting at one place, with whose value each one is. */
export const useRuleSettings = (projectId: string, place: SettingsPlace) =>
  useQuery({
    queryKey: QUERY_KEYS.ruleSettings(projectId, placeKey(place)),
    queryFn: ({ signal }) => getJson<RuleSettingsResponse>(settingsPath(projectId, place), signal),
  });

/** What is about to be chosen for a plan and is written nowhere yet. */
export interface PermissionsAsked {
  readonly profile?: string;
  /** The member settings a start would take; empty for the project's own. */
  readonly settings?: string;
}

/** What a shift of this place may do and who says so. It follows the settings, so it reads again with them. */
export const usePermissions = (projectId: string, place: SettingsPlace, { profile = "", settings = "" }: PermissionsAsked = {}) =>
  useQuery({
    queryKey: [...QUERY_KEYS.ruleSettings(projectId, placeKey(place)), "permissions", profile, settings],
    queryFn: ({ signal }) =>
      getJson<PermissionsResponse>(
        withQuery(fillPath(PLAN_PATHS.permissions, { projectId }), { ...placeQuery(place), ...(profile === "" ? {} : { [PERMISSIONS_PROFILE]: profile }), ...(settings === "" ? {} : { [PERMISSIONS_SETTINGS]: settings }) }),
        signal,
      ),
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
