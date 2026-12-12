import { FOLLOW_APP_LANGUAGE, VOICE_CONSENTS, VOICE_MODES, type VoiceSettings } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { LANGUAGES } from "@core/languages";
import { SegmentedControl, Select, Stack, Switch, Text } from "@mantine/core";
import { ApiError } from "@shared/api/client";
import { useUpdateSettings } from "@shared/settings/use-settings";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { useSpeechLanguage, useVoiceEngine, useVoiceEngineIds, useVoices } from "@shared/voice/context";
import { useLanguageName } from "@shared/voice/language-name";
import { sameLanguage, voiceFor } from "@shared/voice/speech-language";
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
  const chosen = voiceFor(offered, language, voice.voices[language]);
  const tags = new Set([...LANGUAGES.map((entry) => entry.code), ...voices.map((candidate) => candidate.language), ...(voice.language === null ? [] : [voice.language])]);
  const languages = [...tags].map((tag) => ({ value: tag, label: languageName(tag) })).sort((a, b) => a.label.localeCompare(b.label));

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
            {consent.error !== null && <StateView state={{ kind: "failed", message: tCommon(`errors.${consent.error instanceof ApiError ? consent.error.code : "internal"}`) }} />}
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
            searchable
            data={[{ value: FOLLOW_APP_LANGUAGE, label: t("voice.settings.language.app") }, ...languages]}
          />
        )}
      </SettingRow>
      <SettingRow label={t("voice.settings.voice.label", { language: languageName(language) })} hint={t("voice.settings.voice.hint")} alignTop>
        {(labelId) =>
          engine.synthesizer === null ? (
            <Text size="sm" c="dimmed">
              {t("voice.settings.voice.unavailable")}
            </Text>
          ) : (
            <Select
              aria-labelledby={labelId}
              placeholder={t("voice.settings.voice.engine")}
              value={voice.voices[language] === undefined ? null : (chosen?.id ?? null)}
              onChange={(value) => { call("voice.pick", value === null ? { language } : { language, voice: value }); }}
              searchable
              clearable
              data={offered.map((candidate) => ({ value: candidate.id, label: candidate.onDevice ? candidate.name : t("voice.settings.voice.online", { name: candidate.name }) }))}
            />
          )
        }
      </SettingRow>
      <SettingRow label={t("voice.settings.autoRead.label")} hint={t("voice.settings.autoRead.hint")}>
        {(labelId) => <Switch aria-labelledby={labelId} checked={voice.autoRead} onChange={(event) => { call("voice.set", { autoRead: event.currentTarget.checked }); }} />}
      </SettingRow>
    </Section>
  );
};
