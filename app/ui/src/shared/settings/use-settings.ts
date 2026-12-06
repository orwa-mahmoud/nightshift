import type { SettingsPatch, SettingsResponse } from "@contracts/settings";
import { SETTINGS_PATHS } from "@contracts/settings";
import { QUERY_KEYS } from "@core/constants";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";

export const useSettings = () =>
  useQuery({ queryKey: QUERY_KEYS.settings, queryFn: () => getJson<SettingsResponse>(SETTINGS_PATHS.settings) });

const useSettingsMutation = <V>(send: (value: V) => Promise<SettingsResponse>) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: send,
    onSuccess: (response) => queryClient.setQueryData(QUERY_KEYS.settings, response),
  });
};

/** Saves one part of the settings; the screen shows the result the server kept. */
export const useUpdateSettings = () =>
  useSettingsMutation((patch: SettingsPatch) => sendJson<SettingsResponse>(SETTINGS_PATHS.settings, "PUT", patch));

export const useSetBackground = () =>
  useSettingsMutation((file: File) => sendJson<SettingsResponse>(SETTINGS_PATHS.background, "PUT", file, file.type));

export const useRemoveBackground = () =>
  useSettingsMutation(() => sendJson<SettingsResponse>(SETTINGS_PATHS.background, "DELETE"));
