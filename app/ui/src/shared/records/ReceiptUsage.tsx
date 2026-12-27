import type { TokenCount } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { isoOfEpoch } from "@core/time";
import { Group, Stack, Text, Tooltip } from "@mantine/core";
import { useFormat } from "@shared/format";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { useTranslation } from "react-i18next";
import type { ReceiptParts, ReceiptSession } from "./receipt-parts";

const PERCENT = 100;

/** The tokens of an item as five bars on one scale, each with its figure. */
const TokenChart = ({ tokens }: Readonly<{ tokens: TokenCount }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const rows = [
    ["input", tokens.input],
    ["cacheWrite", tokens.cacheWrite],
    ["cacheRead", tokens.cacheRead],
    ["output", tokens.output],
    ["reasoning", tokens.reasoning],
  ] as const;
  const most = Math.max(1, ...rows.map(([, amount]) => amount));
  const label = (name: (typeof rows)[number][0]): string => t(`receipt.tokens.${name}`);
  return (
    <Stack gap={3} data-testid="receipt-tokens" role="img" aria-label={format.names(rows.map(([name, amount]) => `${label(name)} ${format.number(amount)}`))}>
      {rows.map(([name, amount]) => (
        <Group key={name} gap="xs" wrap="nowrap" aria-hidden>
          <Text size="xs" c="dimmed" w={92} style={{ flex: "none" }}>
            {label(name)}
          </Text>
          <div style={{ flex: 1, height: 6, borderRadius: 3, background: "color-mix(in srgb, var(--mantine-primary-color-filled) 10%, transparent)" }}>
            <div style={{ width: `${String((amount / most) * PERCENT)}%`, height: "100%", borderRadius: 3, background: "var(--mantine-primary-color-filled)" }} />
          </div>
          <Text size="xs" w={56} ta="end" style={{ flex: "none", fontVariantNumeric: "tabular-nums" }}>
            {format.compact(amount)}
          </Text>
        </Group>
      ))}
    </Stack>
  );
};

/** The receipt's sessions on one bar, each placed by when it ran and coloured by its model. */
const SessionsBar = ({ sessions }: Readonly<{ sessions: readonly ReceiptSession[] }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const from = Math.min(...sessions.map((session) => session.start));
  const to = Math.max(...sessions.map((session) => session.end));
  const span = Math.max(1, to - from);
  const between = (start: number, end: number) => format.range(isoOfEpoch(start), isoOfEpoch(end));
  const who = (session: ReceiptSession) =>
    [session.host === null ? null : tAgents(`hosts.${session.host}`, { defaultValue: session.host }), modelNameOf(session.model ?? "") ?? t("modelNotRecorded")].filter((part) => part !== null).join(" · ");
  const pausedText = (session: ReceiptSession): string => {
    const reason = session.pauseReason === null ? "" : ` (${session.pauseReason})`;
    return ` · ${t("receipt.paused", { time: format.duration(session.pausedSeconds) })}${reason}`;
  };
  const endedText = (session: ReceiptSession): string => {
    const how = t(`receipt.ended.${session.ended}`, { defaultValue: session.ended.replaceAll("-", " ") });
    return ` · ${how}`;
  };
  return (
    <Stack gap="xs" data-testid="receipt-sessions">
      <div style={{ position: "relative", height: 14, borderRadius: 7, background: "color-mix(in srgb, var(--mantine-primary-color-filled) 10%, transparent)" }} dir="ltr">
        {sessions.map((session) => (
          <Tooltip key={session.id} label={`${who(session)} · ${format.duration(session.workingSeconds)}`}>
            <div
              data-testid="receipt-session"
              style={{
                position: "absolute",
                insetBlock: 0,
                left: `${String(((session.start - from) / span) * PERCENT)}%`,
                width: `${String(Math.max(1, ((session.end - session.start) / span) * PERCENT))}%`,
                borderRadius: 7,
                background: modelColourOf(session.model ?? ""),
              }}
            />
          </Tooltip>
        ))}
      </div>
      <Stack gap={2} component="ol" m={0} p={0} style={{ listStyle: "none" }}>
        {sessions.map((session) => (
          <Group key={session.id} component="li" gap="xs" wrap="nowrap">
            <span style={{ width: 8, height: 8, borderRadius: "50%", flex: "none", background: modelColourOf(session.model ?? "") }} />
            <Text size="xs" style={{ overflowWrap: "anywhere" }}>
              {between(session.start, session.end)} · {who(session)} · {t("receipt.worked", { time: format.duration(session.workingSeconds) })}
              {session.pausedSeconds > 0 && pausedText(session)}
              {session.ended !== "" && endedText(session)}
            </Text>
          </Group>
        ))}
      </Stack>
    </Stack>
  );
};

/** Whether a receipt records any of what its item took. */
export const hasUsage = ({ sessions, tokens }: Pick<ReceiptParts, "sessions" | "tokens">): boolean => sessions.length > 0 || tokens !== null;

/** What an item took, as its receipt records it: its sessions, its tokens and where its time went. */
export const ReceiptUsage = ({ parts, context }: Readonly<{ parts: ReceiptParts; context: BlockContext }>) => (
  <>
    {parts.sessions.length > 0 && <SessionsBar sessions={parts.sessions} />}
    {parts.tokens !== null && <TokenChart tokens={parts.tokens} />}
    <Blocks blocks={parts.timeStates} context={context} />
  </>
);
