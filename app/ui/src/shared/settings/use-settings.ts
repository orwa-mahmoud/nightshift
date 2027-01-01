import { type AlertSettings, type AlertSettingsPatch, DEFAULT_ALERTS } from "@contracts/alerts";
import type { AppSettings, AttachmentSettings, ChatSettings, CharacterSettings, ContextThresholds, ModelPreferences, ModelPreferencesPatch, PersonPatch, PersonSetting, PlanWarningSettings, SettingsPatch, SettingsResponse } from "@contracts/settings";
import { CONTEXT_THRESHOLDS, DEFAULT_APPEARANCE, DEFAULT_ATTACHMENTS, DEFAULT_CHAT, DEFAULT_CHARACTERS, DEFAULT_PLAN_WARNINGS, MOTIONS, NO_MODEL_PREFERENCES, SETTINGS_PATHS } from "@contracts/settings";
import { APPROVAL_POLICIES, type ApprovalPolicy } from "@contracts/catalog";
import { QUERY_KEYS } from "@core/constants";
import { useReducedMotion } from "@mantine/hooks";
import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { takeAnswer } from "../api/take-answer";
import { PERSON_CLICK } from "../delegation/api";

/** The person's settings, read again on coming back to a tab: another one may have changed them meanwhile. */
export const settingsQuery = queryOptions({
  queryKey: QUERY_KEYS.settings,
  queryFn: ({ signal }) => getJson<SettingsResponse>(SETTINGS_PATHS.settings, signal),
  refetchOnWindowFocus: true,
});

export const useSettings = () => useQuery(settingsQuery);

/**
 * The settings as the server sent them. The screens can be newer than the core that serves them,
 * so a setting that core does not know yet is absent, and its reader falls back to the shipped value.
 */
const useSentSettings = (): Partial<AppSettings> | undefined => {
  const response: Partial<SettingsResponse> | undefined = useSettings().data;
  return response?.settings;
};

/** The person's choices about models: their order, the hidden ones and the ones turned off. */
export const useModelPreferences = (): ModelPreferences => useSentSettings()?.models ?? NO_MODEL_PREFERENCES;

/** The shares of a model's window from which the ring by the composer turns amber, then red. */
export const useContextThresholds = (): ContextThresholds => useSentSettings()?.contextThresholds ?? CONTEXT_THRESHOLDS;

/** What the person set about attachments: the largest a message may carry, or none. */
export const useAttachmentSettings = (): AttachmentSettings => useSentSettings()?.attachments ?? DEFAULT_ATTACHMENTS;

/** How the app's conversations use the machine and an agent's context; 0 sets no limit. */
export const useChatSettings = (): ChatSettings => useSentSettings()?.chat ?? DEFAULT_CHAT;

/** How characters show: with `plain`, agents by host and model alone. */
export const useCharacterSettings = (): CharacterSettings => useSentSettings()?.characters ?? DEFAULT_CHARACTERS;

/** The warnings about a plan the person turned on; a project may choose for itself. */
export const usePlanWarnings = (): PlanWarningSettings => useSentSettings()?.planWarnings ?? DEFAULT_PLAN_WARNINGS;

/** What the person is told of their computer by itself, and from which figures. */
export const useAlertSettings = (): AlertSettings => useSentSettings()?.alerts ?? DEFAULT_ALERTS;

/** Which of an agent's changes the person is asked about first. */
export const useAskBefore = (): ApprovalPolicy => useSentSettings()?.askBefore ?? APPROVAL_POLICIES.writes;

/** Whether movement is kept still: the system asks for less, or the person does for the app. The global styles still what they animate; this is for what a script moves. */
export const useLessMotion = (): boolean => {
  const system = useReducedMotion();
  const chosen = useSentSettings()?.motion ?? DEFAULT_APPEARANCE.motion;
  return system || chosen === MOTIONS.reduced;
};

const SETTINGS_CHANGE = ["settings-change"] as const;

/**
 * Sends the changes of the settings one after the other, from wherever on the page they are made. Each
 * answer holds every setting, so only the last one shows: one before it would put back what the person
 * has changed again since.
 */
const useSettingsMutation = <V>(send: (value: V) => Promise<SettingsResponse>) => {
  const queryClient = useQueryClient();
  const isLast = () => queryClient.isMutating({ mutationKey: SETTINGS_CHANGE }) <= 1;
  return useMutation({
    mutationKey: SETTINGS_CHANGE,
    scope: { id: SETTINGS_CHANGE.join(":") },
    mutationFn: send,
    onSuccess: (response) => { if (isLast()) takeAnswer(queryClient, QUERY_KEYS.settings, response); },
    // The ones before it may have been saved, and have not shown yet.
    onError: () => { if (isLast()) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.settings }); },
  });
};

/** Saves one part of the settings; the screen shows the result the server kept. */
export const useUpdateSettings = () =>
  useSettingsMutation((patch: SettingsPatch) => sendJson<SettingsResponse>(SETTINGS_PATHS.settings, "PUT", patch));

/** Saves limits of the alerts, and has what they tell worked out again. */
export const useChangeAlerts = () => {
  const queryClient = useQueryClient();
  return useSettingsMutation(async (alerts: AlertSettingsPatch) => {
    const answer = await sendJson<SettingsResponse>(SETTINGS_PATHS.settings, "PUT", { alerts } satisfies SettingsPatch);
    void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.alerts });
    return answer;
  });
};

/** What a change about models sends, worked out from the choices as they stand when it goes. */
export type ModelPreferencesChange = (now: ModelPreferences) => ModelPreferencesPatch;

/**
 * Saves the person's choices about models one after the other. A list of models is sent whole, so
 * a change starts from the choices the server holds: the ones a change before it left, in this tab or another.
 */
export const useChangeModelPreferences = () => {
  const queryClient = useQueryClient();
  return useSettingsMutation(async (change: ModelPreferencesChange) => {
    const { settings: now }: { readonly settings: Partial<AppSettings> } = await queryClient.query({ ...settingsQuery, staleTime: 0 });
    return sendJson<SettingsResponse>(SETTINGS_PATHS.settings, "PUT", { models: change(now.models ?? NO_MODEL_PREFERENCES) } satisfies SettingsPatch);
  });
};

export const useSetBackground = () =>
  useSettingsMutation((file: File) => sendJson<SettingsResponse>(SETTINGS_PATHS.background, "PUT", file, file.type));

export const useRemoveBackground = () =>
  useSettingsMutation(() => sendJson<SettingsResponse>(SETTINGS_PATHS.background, "DELETE"));

/** Who the person is on their records, for every project on their computer. */
export const usePerson = () =>
  useQuery({ queryKey: QUERY_KEYS.person, queryFn: ({ signal }) => getJson<PersonSetting>(SETTINGS_PATHS.person, signal) });

/** Saves the person's name, their computer's, or what they sign, from their own click; the screen shows what the server kept. */
export const useUpdatePerson = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (patch: PersonPatch) => sendJson<PersonSetting>(SETTINGS_PATHS.person, "PUT", patch, undefined, PERSON_CLICK),
    onSuccess: (person) => { takeAnswer(queryClient, QUERY_KEYS.person, person); },
  });
};
