import { VOICE_CONSENTS, VOICE_MODES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { useReturnFocus } from "@shared/hooks/use-return-focus";
import { useLanguageName } from "@shared/voice/language-name";
import { ActionIcon, Button, Group, Paper, Stack, Text, Tooltip, VisuallyHidden } from "@mantine/core";
import { IconMicrophone, IconMicrophoneOff } from "@tabler/icons-react";
import { type KeyboardEvent, type PointerEvent, useEffect, useId, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Dictation } from "./use-dictation";

const HOLD_KEYS: ReadonlySet<string> = new Set([" ", "Enter"]);

/** The composer's microphone: asks first, then hears while held or until switched off, as the person set it. */
export const DictationButton = ({ dictation }: Readonly<{ dictation: Dictation }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const reasonId = useId();
  if (!dictation.available) {
    return (
      <Tooltip label={t("voice.dictate.unavailable")} multiline maw={280} events={{ hover: true, focus: true, touch: true }}>
        <ActionIcon size="lg" variant="subtle" color="gray" aria-disabled="true" data-disabled aria-label={t("voice.dictate.ask")} aria-describedby={reasonId} data-testid="dictate">
          <IconMicrophoneOff size={18} />
          <VisuallyHidden id={reasonId}>{t("voice.dictate.unavailable")}</VisuallyHidden>
        </ActionIcon>
      </Tooltip>
    );
  }
  if (dictation.consent !== VOICE_CONSENTS.granted) {
    if (dictation.consent === VOICE_CONSENTS.refused) {
      const reason = t("voice.dictate.consent.refused", { engine: t(`voice.engines.${dictation.engine}`) });
      return (
        <Tooltip label={reason} multiline maw={280} events={{ hover: true, focus: true, touch: true }}>
          <ActionIcon size="lg" variant="subtle" color="gray" aria-label={t("voice.dictate.off")} aria-describedby={reasonId} aria-expanded={dictation.asking} onClick={dictation.ask} data-testid="dictate">
            <IconMicrophoneOff size={18} />
            <VisuallyHidden id={reasonId}>{reason}</VisuallyHidden>
          </ActionIcon>
        </Tooltip>
      );
    }
    return (
      <Tooltip label={t("voice.dictate.ask")}>
        <ActionIcon size="lg" variant="subtle" color="gray" aria-label={t("voice.dictate.ask")} aria-expanded={dictation.asking} onClick={dictation.ask} data-testid="dictate">
          <IconMicrophone size={18} />
        </ActionIcon>
      </Tooltip>
    );
  }
  const active = dictation.listening || dictation.paused;
  const look = { size: "lg", variant: active ? "filled" : "default", ...(active ? { color: "red" } : {}), "aria-pressed": active, "data-testid": "dictate" } as const;
  if (dictation.mode === VOICE_MODES.handsFree) {
    const label = active ? t("voice.dictate.stop") : t("voice.dictate.start");
    return (
      <Tooltip label={label}>
        <ActionIcon {...look} aria-label={label} onClick={dictation.toggle}>
          <IconMicrophone size={18} />
        </ActionIcon>
      </Tooltip>
    );
  }
  const press = (event: PointerEvent<HTMLButtonElement>) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    dictation.begin();
  };
  const keyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (!HOLD_KEYS.has(event.key)) return;
    event.preventDefault();
    if (!event.repeat) dictation.begin();
  };
  const keyUp = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (HOLD_KEYS.has(event.key)) dictation.end();
  };
  return (
    <Tooltip label={t("voice.dictate.hold")}>
      <ActionIcon
        {...look}
        aria-label={t("voice.dictate.hold")}
        style={{ touchAction: "none" }}
        onPointerDown={press}
        onPointerUp={dictation.end}
        onPointerCancel={dictation.end}
        onKeyDown={keyDown}
        onKeyUp={keyUp}
        onBlur={dictation.end}
      >
        <IconMicrophone size={18} />
      </ActionIcon>
    </Tooltip>
  );
};

/** Asks, before anything is heard, whether the person's voice may go to the engine, and says where it goes. */
const ConsentQuestion = ({ dictation }: Readonly<{ dictation: Dictation }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const titleId = useId();
  const question = useRef<HTMLDivElement>(null);
  // The question opens away from the button that asked for it; focus follows so it is read and reached.
  useEffect(() => { question.current?.focus(); }, []);
  return (
    <Paper ref={question} p="sm" mb="xs" radius="md" withBorder role="group" aria-labelledby={titleId} tabIndex={-1} data-testid="dictate-consent">
      <Stack gap="xs">
        <Text id={titleId} size="sm" fw={600}>
          {t("voice.dictate.consent.title", { engine: t(`voice.engines.${dictation.engine}`) })}
        </Text>
        <Text size="sm">{t(`voice.dictate.consent.where.${dictation.engine}`)}</Text>
        <Group justify="flex-end" gap="xs">
          <Button size="xs" variant="default" onClick={() => { dictation.answer(VOICE_CONSENTS.refused); }}>
            {t("voice.dictate.consent.refuse")}
          </Button>
          <Button size="xs" onClick={() => { dictation.answer(VOICE_CONSENTS.granted); }}>
            {t("voice.dictate.consent.allow")}
          </Button>
        </Group>
      </Stack>
    </Paper>
  );
};

/** What dictation is doing, said aloud to a screen reader as it changes. */
const useStatus = (dictation: Dictation): string => {
  const { t } = useTranslation(NAMESPACES.chat);
  const languageName = useLanguageName();
  if (dictation.saveFailed) return t("voice.dictate.saveFailed");
  if (dictation.problem !== null) return t(`voice.dictate.problems.${dictation.problem}`, { language: languageName(dictation.language) });
  if (dictation.paused) return t("voice.dictate.paused");
  if (dictation.listening) return t("voice.dictate.listening");
  if (dictation.refusedHere && dictation.consent === VOICE_CONSENTS.refused) return t("voice.dictate.consent.refused", { engine: t(`voice.engines.${dictation.engine}`) });
  return "";
};

/**
 * Above the composer: the consent question, what dictation is doing, the words being heard, and
 * why it is off. The status stays on the page, empty and taking no room, so a screen reader hears it fill.
 */
export const DictationStatus = ({ dictation }: Readonly<{ dictation: Dictation }>) => {
  const status = useStatus(dictation);
  const failed = dictation.saveFailed || dictation.problem !== null;
  // The question takes the focus and leaves with the answer, so the focus goes back to the microphone that asked.
  useReturnFocus(dictation.asking);
  return (
    <>
      {dictation.asking && <ConsentQuestion dictation={dictation} />}
      <div role="status" aria-live="polite" data-testid="dictate-status">
        {status !== "" && (
          <Text size="xs" mb="xs" c={failed ? "red" : "dimmed"}>
            {status}
          </Text>
        )}
      </div>
      {dictation.hearing !== "" && (
        <Text size="sm" mb="xs" c="dimmed" fs="italic" dir="auto" aria-hidden="true" data-testid="dictate-hearing">
          {dictation.hearing}
        </Text>
      )}
    </>
  );
};

/** `text` with `words` added after it, a space between them when both hold something. */
export const withWords = (text: string, words: string): string => (text.trim() === "" ? words : `${text.trimEnd()} ${words}`);
