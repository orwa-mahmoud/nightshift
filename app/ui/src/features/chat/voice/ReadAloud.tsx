import type { TranscriptEntry } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Group, Text, Tooltip, VisuallyHidden } from "@mantine/core";
import { useReader, useReaderState, useSpeechLanguage, useVoiceIdFor, useVoiceSettings } from "@shared/voice/context";
import { reportError } from "@shared/api/report-error";
import { isReadHere } from "@shared/voice/read-once";
import { useLanguageName } from "@shared/voice/language-name";
import { speakable } from "@shared/voice/speech-language";
import { IconPlayerSkipForward, IconPlayerStop, IconVolume, IconVolumeOff, IconX } from "@tabler/icons-react";
import { useEffect, useId, useRef } from "react";
import { useTranslation } from "react-i18next";

/** "Read aloud" on one message; while that message is read, the same button stops the reading. */
export const ReadAloudButton = ({ readKey, text }: Readonly<{ readKey: string; text: string }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const reader = useReader();
  const state = useReaderState(reader);
  const language = useSpeechLanguage();
  const voiceId = useVoiceIdFor(language);
  const reasonId = useId();
  if (reader === null) {
    return (
      <Tooltip label={t("voice.read.unavailable")} multiline maw={280} events={{ hover: true, focus: true, touch: true }}>
        <ActionIcon size="sm" variant="subtle" color="gray" aria-disabled="true" data-disabled aria-label={t("voice.read.start")} aria-describedby={reasonId} data-testid="read-aloud">
          <IconVolumeOff size={14} />
          <VisuallyHidden id={reasonId}>{t("voice.read.unavailable")}</VisuallyHidden>
        </ActionIcon>
      </Tooltip>
    );
  }
  const reading = state.current?.key === readKey;
  const label = reading ? t("voice.read.stop") : t("voice.read.start");
  const toggle = () => {
    if (reading) reader.stop();
    else reader.readNow({ key: readKey, text: speakable(text), language, voiceId });
  };
  return (
    <Tooltip label={label}>
      <ActionIcon size="sm" variant="subtle" color={reading ? "red" : "gray"} aria-label={label} aria-pressed={reading} onClick={toggle} data-testid="read-aloud">
        {reading ? <IconPlayerStop size={14} /> : <IconVolume size={14} />}
      </ActionIcon>
    </Tooltip>
  );
};

/**
 * While something is read aloud: what is happening, with skip and stop; and why a reading failed.
 * The status stays on the page, empty and taking no room, so a screen reader hears it fill.
 */
export const ReadingBar = () => {
  const { t } = useTranslation(NAMESPACES.chat);
  const reader = useReader();
  const state = useReaderState(reader);
  const language = useSpeechLanguage();
  const languageName = useLanguageName();
  const reading = state.current !== null;
  useEffect(() => reader?.withControls(), [reader]);
  return (
    <Group gap="xs" wrap="nowrap" justify="space-between" mb={reading || state.problem !== null ? "xs" : 0} data-testid="reading-bar">
      <div role="status" aria-live="polite" style={{ minWidth: 0 }}>
        {reading && (
          <Text size="xs" c="dimmed">
            {t("voice.read.reading")}
            {state.waiting.length > 0 && ` ${t("voice.read.waiting", { count: state.waiting.length })}`}
          </Text>
        )}
        {state.problem !== null && (
          <Text size="xs" c="red">
            {t(`voice.read.problems.${state.problem}`, { language: languageName(language) })}
          </Text>
        )}
      </div>
      {reader !== null && reading && (
        <Group gap={2} wrap="nowrap">
          <Tooltip label={t("voice.read.skip")}>
            <ActionIcon size="sm" variant="subtle" color="gray" aria-label={t("voice.read.skip")} onClick={() => { reader.skip(); }}>
              <IconPlayerSkipForward size={14} />
            </ActionIcon>
          </Tooltip>
          <Tooltip label={t("voice.read.stop")}>
            <ActionIcon size="sm" variant="subtle" color="red" aria-label={t("voice.read.stop")} onClick={() => { reader.stop(); }}>
              <IconPlayerStop size={14} />
            </ActionIcon>
          </Tooltip>
        </Group>
      )}
      {reader !== null && !reading && state.problem !== null && (
        <Tooltip label={t("voice.read.dismiss")}>
          <ActionIcon size="sm" variant="subtle" color="gray" aria-label={t("voice.read.dismiss")} onClick={() => { reader.stop(); }}>
            <IconX size={14} />
          </ActionIcon>
        </Tooltip>
      )}
    </Group>
  );
};

/** The key one message of one conversation is read under. */
export const readKeyOf = (sessionId: string, entryKey: string): string => `${sessionId}\n${entryKey}`;

interface Seen {
  readonly sessionId: string | null;
  readonly count: number;
}

/**
 * Reads each answer aloud as it arrives, when the person has that switched on. A conversation
 * opened with its history starts after it; one begun on this screen starts from its first answer.
 * Of several windows that show the conversation, one reads.
 */
export const useAutoRead = (sessionId: string | null, entries: readonly { readonly key: string; readonly item: TranscriptEntry }[], loaded: boolean): void => {
  const { autoRead } = useVoiceSettings();
  const reader = useReader();
  const language = useSpeechLanguage();
  const voiceId = useVoiceIdFor(language);
  const seen = useRef<Seen | null>(null);
  useEffect(() => {
    if (sessionId === null) {
      seen.current = { sessionId: null, count: 0 };
      return;
    }
    if (!loaded) return;
    const before = seen.current;
    const begunHere = before !== null && before.sessionId === null;
    const from = before?.sessionId === sessionId || begunHere ? before.count : entries.length;
    seen.current = { sessionId, count: entries.length };
    if (!autoRead || reader === null) return;
    for (const { key, item } of entries.slice(from)) {
      if (item.kind !== "message" || item.role !== "agent") continue;
      const text = speakable(item.text);
      if (text === "") continue;
      const reading = { key: readKeyOf(sessionId, key), text, language, voiceId };
      isReadHere(reading.key)
        .then((isHere) => { if (isHere) reader.readNext(reading); })
        .catch((error: unknown) => { reportError(error, "voice:read"); });
    }
  }, [sessionId, entries, loaded, autoRead, reader, language, voiceId]);
};
