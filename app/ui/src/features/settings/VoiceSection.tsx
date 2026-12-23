import { FOLLOW_APP_LANGUAGE, VOICE_CONSENTS, VOICE_MODES, type VoiceSettings } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { LANGUAGES } from "@core/languages";
import { SegmentedControl, Select, Stack, Switch, Text } from "@mantine/core";
import { errorCodeOf } from "@shared/api/client";
import { useUpdateSettings } from "@shared/settings/use-settings";
import { withSaved } from "@shared/ui/choices";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useClearButton } from "@shared/ui/use-clear-button";
import { useSpeechLanguage, useVoiceEngine, useVoiceEngineIds, useVoices } from "@shared/voice/context";
import { useLanguageName } from "@shared/voice/language-name";
import { sameLanguage } from "@shared/voice/speech-language";
import { useTranslation } from "react-i18next";
import { SettingRow } from "./SettingRow";

/** The consent choice that forgets the person's answer, so the microphone asks again. */
const ASK_FIRST = "ask";

interface Props {
  readonly voice: VoiceSettings;
  /** Calls one of the catalog's actions, as every other setting does. */
  readonly call: (key: string, args: Record<string, unknown>) => void;
}

/** Dictation and reading aloud: the engine and what it may hear, the microphone, the language, the voice and whether answers are read as they arrive. */
export const VoiceSection = ({ voice, call }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const { t: tCommon } = useTranslation();
  const engineIds = useVoiceEngineIds();
  const engine = useVoiceEngine();
  const voices = useVoices();
  const language = useSpeechLanguage();
  const languageName = useLanguageName();
  const consent = useUpdateSettings();
  const offered = voices.filter((candidate) => sameLanguage(candidate.language, language));
  /** The voice picked for this language; one the engine no longer has stays picked until the person picks another. */
  const picked = voice.voices[language] ?? null;
  const isGone = picked !== null && voices.length > 0 && !offered.some((candidate) => candidate.id === picked);
  const tags = new Set([...LANGUAGES.map((entry) => entry.code), ...voices.map((candidate) => candidate.language), ...(voice.language === null ? [] : [voice.language])]);
  const languages = [...tags].map((tag) => ({ value: tag, label: languageName(tag) })).sort((a, b) => a.label.localeCompare(b.label));
  const voiceField = t("voice.settings.voice.label", { language: languageName(language) });
  const clearVoice = useClearButton({ label: voiceField });

  return (
    <Section title={t("voice.settings.title")}>
      <SettingRow label={t("voice.settings.engine.label")} hint={t("voice.settings.engine.hint")}>
        {(labelId) => (
          <Select
            aria-labelledby={labelId}
            value={voice.engine}
            onChange={(value) => { if (value !== null) call("voice.set", { engine: value }); }}
            allowDeselect={false}
            data={engineIds.map((id) => ({ value: id, label: t(`voice.engines.${id}`) }))}
          />
        )}
      </SettingRow>
      <SettingRow label={t("voice.settings.consent.label")} hint={t(`voice.dictate.consent.where.${voice.engine}`)} alignTop>
        {(labelId) => (
          <Stack gap="sm">
            <SegmentedControl
              fullWidth
              aria-labelledby={labelId}
              value={voice.consent[voice.engine] ?? ASK_FIRST}
              onChange={(value) => { consent.mutate({ voice: { consent: { [voice.engine]: value === ASK_FIRST ? null : value } } }); }}
              data={[{ value: ASK_FIRST, label: t("voice.settings.consent.ask") }, ...Object.values(VOICE_CONSENTS).map((value) => ({ value, label: t(`voice.settings.consent.${value}`) }))]}
            />
            {engine.recognizer === null && (
              <Text size="sm" c="dimmed">
                {t("voice.dictate.unavailable")}
              </Text>
            )}
            {consent.error !== null && <StateView state={{ kind: "failed", message: tCommon(`errors.${errorCodeOf(consent.error)}`) }} />}
          </Stack>
        )}
      </SettingRow>
      <SettingRow label={t("voice.settings.mode.label")} hint={t("voice.settings.mode.hint")}>
        {(labelId) => (
          <SegmentedControl
            fullWidth
            aria-labelledby={labelId}
            value={voice.mode}
            onChange={(mode) => { call("voice.set", { mode }); }}
            data={Object.values(VOICE_MODES).map((value) => ({ value, label: t(`voice.settings.mode.${value}`) }))}
          />
        )}
      </SettingRow>
      <SettingRow label={t("voice.settings.language.label")} hint={t("voice.settings.language.hint")}>
        {(labelId) => (
          <Select
            aria-labelledby={labelId}
            value={voice.language ?? FOLLOW_APP_LANGUAGE}
            onChange={(value) => { call("voice.set", { language: value ?? FOLLOW_APP_LANGUAGE }); }}
            allowDeselect={false}
            nothingFoundMessage={tCommon("states.noMatch")}
            searchable
            data={[{ value: FOLLOW_APP_LANGUAGE, label: t("voice.settings.language.app") }, ...languages]}
          />
        )}
      </SettingRow>
      <SettingRow label={voiceField} hint={t("voice.settings.voice.hint")} alignTop>
        {(labelId) => {
          if (engine.synthesizer === null || (offered.length === 0 && picked === null)) {
            return (
              <Text size="sm" c="dimmed">
                {engine.synthesizer === null ? t("voice.settings.voice.unavailable") : t("voice.settings.voice.none", { language: languageName(language) })}
              </Text>
            );
          }
          return (
            <Stack gap={4}>
              <Select
                aria-labelledby={labelId}
                placeholder={t("voice.settings.voice.engine")}
                value={picked}
                onChange={(value) => { call("voice.pick", value === null ? { language } : { language, voice: value }); }}
                nothingFoundMessage={tCommon("states.noMatch")}
                searchable
                clearable
                clearButtonProps={clearVoice}
                data={withSaved(offered.map((candidate) => ({ value: candidate.id, label: candidate.onDevice ? candidate.name : t("voice.settings.voice.online", { name: candidate.name }) })), [picked], () => t("voice.settings.voice.goneName"))}
              />
              {isGone && (
                <Text size="xs" c="orange" role="status">
                  {t("voice.settings.voice.gone")}
                </Text>
              )}
            </Stack>
          );
        }}
      </SettingRow>
      <SettingRow label={t("voice.settings.autoRead.label")} hint={t("voice.settings.autoRead.hint")}>
        {(labelId) => <Switch aria-labelledby={labelId} checked={voice.autoRead} onChange={(event) => { call("voice.set", { autoRead: event.currentTarget.checked }); }} />}
      </SettingRow>
    </Section>
  );
};
