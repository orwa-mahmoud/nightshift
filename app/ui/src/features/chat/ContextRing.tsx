import type { ContextPart } from "@contracts/chat";
import { CHAT_PATHS, CONTEXT_PARTS } from "@contracts/chat";
import { CONTEXT_THRESHOLDS } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Button, Popover, RingProgress, Stack, Text, UnstyledButton } from "@mantine/core";
import { sendJson } from "@shared/api/client";
import type { ContextState, WindowOf } from "@shared/chat/context";
import { RING_TONES, shareOf, sizeLabel, toneOf } from "@shared/chat/context";
import { useFormat } from "@shared/format";
import { useSettings } from "@shared/settings/use-settings";
import { useMutation } from "@tanstack/react-query";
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

/**
 * How much room the conversation has left: a ring that fills with the share of the model's
 * window in use, the window's size in its centre. With no window, or nothing reported yet, the
 * ring stays empty and neutral. Opening it lists what the host reports and offers to compact.
 */
export const ContextRing = ({ sessionId, agent, context, window, canCompact }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const format = useFormat();
  const settings = useSettings();
  const thresholds = settings.data?.settings.contextThresholds ?? CONTEXT_THRESHOLDS;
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
    <Popover position="top-end" withArrow shadow="md" width={300}>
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
            {context.used === null
              ? t("context.unknownUse", { agent })
              : window === null || percent === null
                ? t("context.inUseAlone", { used: format.number(context.used) })
                : t("context.inUseOf", { used: format.number(context.used), window: format.number(window.tokens), percent })}
          </Row>
          <Row label={t("context.window")}>
            {window === null ? t("context.unknownWindow") : `${t("context.windowTokens", { tokens: format.number(window.tokens) })} · ${t(`context.sources.${window.source}`, { agent })}`}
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
          {canCompact && sessionId !== null ? (
            <>
              <Button size="compact-sm" variant="light" loading={compact.isPending} onClick={() => { compact.mutate(); }}>
                {t("context.compact")}
              </Button>
              <Text size="xs" c={compact.isError ? "red" : "dimmed"} role={compact.isError || compact.isSuccess ? "status" : undefined}>
                {compact.isSuccess ? t("context.compactAsked", { agent }) : t("context.compactHint", { agent })}
              </Text>
            </>
          ) : (
            sessionId !== null && (
              <Text size="xs" c="dimmed">
                {t("context.noCompact", { agent })}
              </Text>
            )
          )}
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
};
