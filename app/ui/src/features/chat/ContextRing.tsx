import type { ContextPart } from "@contracts/chat";
import { CHAT_PATHS, CONTEXT_PARTS } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { Button, Popover, RingProgress, Stack, Text, UnstyledButton } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import { useFailureText } from "@shared/api/failure";
import type { ContextState, WindowOf } from "@shared/chat/context";
import { RING_TONES, shareOf, sizeLabel, toneOf } from "@shared/chat/context";
import { useFormat } from "@shared/format";
import { useContextThresholds } from "@shared/settings/use-settings";
import { RELEASES_FOCUS } from "@shared/ui/releases-focus";
import { type UseMutationResult, useMutation } from "@tanstack/react-query";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";

const TONE_COLOURS = { [RING_TONES.neutral]: "gray", [RING_TONES.calm]: "teal", [RING_TONES.amber]: "yellow", [RING_TONES.red]: "red" } as const;
const RING_SIZE = 40;
const RING_THICKNESS = 4;

interface Props {
  /** The conversation the ring is for; null before it has started. */
  readonly sessionId: string | null;
  /** The agent's name as a person reads it. */
  readonly agent: string;
  readonly context: ContextState;
  /** The window that applies, and where its size comes from; null when nobody names one. */
  readonly window: WindowOf | null;
  /** Whether the agent can compact the conversation on request. */
  readonly canCompact: boolean;
}

const Row = ({ label, children }: Readonly<{ label: string; children: string }>) => (
  <Stack gap={0}>
    <Text size="xs" c="dimmed">
      {label}
    </Text>
    <Text size="sm" style={{ fontVariantNumeric: "tabular-nums" }}>
      {children}
    </Text>
  </Stack>
);

type ChatT = TFunction<typeof NAMESPACES.chat>;
type Format = ReturnType<typeof useFormat>;

/** The tokens in use: unknown, alone when no window applies, or out of the window with its share. */
const inUseText = (t: ChatT, format: Format, { used, window, percent, agent }: Readonly<{ used: number | null; window: WindowOf | null; percent: number | null; agent: string }>): string => {
  if (used === null) return t("context.unknownUse", { agent });
  if (window === null || percent === null) return t("context.inUseAlone", { used: format.number(used) });
  return t("context.inUseOf", { used: format.number(used), window: format.number(window.tokens), percent });
};

/** The window's size and where it comes from, or that nobody names one. */
const windowText = (t: ChatT, format: Format, window: WindowOf | null, agent: string): string => {
  if (window === null) return t("context.unknownWindow");
  const tokens = t("context.windowTokens", { tokens: format.number(window.tokens) });
  const source = t(`context.sources.${window.source}`, { agent });
  return `${tokens} · ${source}`;
};

/** The way to compact the conversation where the agent has one, or that it has none. */
const Compact = ({ compact, agent, canCompact }: Readonly<{ compact: UseMutationResult<undefined, Error, void>; agent: string; canCompact: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const failure = useFailureText();
  if (!canCompact) {
    return (
      <Text size="xs" c="dimmed">
        {t("context.noCompact", { agent })}
      </Text>
    );
  }
  return (
    <>
      <Button size="compact-sm" variant="light" loading={compact.isPending} onClick={() => { compact.mutate(); }}>
        {t("context.compact")}
      </Button>
      <Text size="xs" c="dimmed" role={compact.isSuccess ? "status" : undefined}>
        {compact.isSuccess ? t("context.compactAsked", { agent }) : t("context.compactHint", { agent })}
      </Text>
      {compact.isError && (
        <Text size="xs" c="red" role="alert">
          {failure(compact.error)}
        </Text>
      )}
    </>
  );
};

/**
 * How much room the conversation has left: a ring that fills with the share of the model's
 * window in use, the window's size in its centre. With no window, or nothing reported yet, the
 * ring stays empty and neutral. Opening it lists what the host reports and offers to compact.
 */
export const ContextRing = ({ sessionId, agent, context, window, canCompact }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  const thresholds = useContextThresholds();
  const share = shareOf(context.used, window);
  const tone = toneOf(share, thresholds);
  const percent = share === null ? null : Math.round(share * 100);
  const compact = useMutation({ mutationFn: () => sendJson<undefined>(CHAT_PATHS.compact(sessionId ?? ""), "POST") });
  const size = window === null ? "" : sizeLabel(window.tokens);
  const summary = percent === null || window === null ? t("context.unknown") : t("context.share", { percent, window: size });
  const parts = Object.values(CONTEXT_PARTS);
  const reported = parts.filter((part: ContextPart) => context.parts[part] !== undefined);
  const missing = parts.filter((part: ContextPart) => context.parts[part] === undefined);

  return (
    <Popover position="top-end" withArrow shadow="md" width={300} trapFocus {...RELEASES_FOCUS}>
      <Popover.Target>
        <UnstyledButton aria-label={`${t("context.open")}: ${summary}`} style={{ flex: "none", borderRadius: "50%" }} data-testid="context-ring" data-tone={tone} data-percent={percent ?? ""}>
          <RingProgress
            size={RING_SIZE}
            thickness={RING_THICKNESS}
            roundCaps
            sections={share === null ? [] : [{ value: Math.min(100, share * 100), color: TONE_COLOURS[tone] }]}
            label={
              <Text size="10px" ta="center" fw={600} {...(tone === RING_TONES.neutral ? { c: "dimmed" } : {})} style={{ fontVariantNumeric: "tabular-nums", lineHeight: 1 }} data-testid="context-window">
                {size}
              </Text>
            }
          />
        </UnstyledButton>
      </Popover.Target>
      <Popover.Dropdown data-testid="context-panel">
        <Stack gap="xs">
          <Text size="sm" fw={600}>
            {t("context.title")}
          </Text>
          <Row label={t("context.inUse")}>
            {inUseText(t, format, { used: context.used, window, percent, agent })}
          </Row>
          <Row label={t("context.window")}>
            {windowText(t, format, window, agent)}
          </Row>
          {reported.map((part) => (
            <Row key={part} label={t(`context.parts.${part}`)}>
              {t("context.windowTokens", { tokens: format.number(context.parts[part] ?? 0) })}
            </Row>
          ))}
          {missing.length > 0 && (
            <Text size="xs" c="dimmed" data-testid="context-not-reported">
              {t("context.notReported", { agent })}: {missing.map((part) => t(`context.parts.${part}`)).join("; ")}
            </Text>
          )}
          {sessionId !== null && <Compact compact={compact} agent={agent} canCompact={canCompact} />}
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
};
