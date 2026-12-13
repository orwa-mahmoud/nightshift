import type { ToolDensity } from "@contracts/settings";
import { TOOL_DENSITIES } from "@contracts/settings";
import { NAMESPACES } from "@core/constants";
import { Badge, Code, Group, Loader, Stack, Text, Tooltip } from "@mantine/core";
import { withKeys } from "@shared/ui/keys";
import { IconAlertTriangle, IconFileText, IconPencil, IconSearch, IconTerminal2, IconTool } from "@tabler/icons-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { ToolCall, ToolKind } from "./chat-thread";
import { commandOf, diffLines, editOf, filesFound, toolKind, toolSummary } from "./chat-thread";

const SECOND_MS = 1000;
const MINUTE_S = 60;
const ICON = 14;
const RESULT_MAX_HEIGHT = 240;

const ICONS: Readonly<Record<ToolKind, typeof IconTool>> = {
  edit: IconPencil,
  command: IconTerminal2,
  search: IconSearch,
  read: IconFileText,
  other: IconTool,
};

const DIFF_COLOURS = { "+": "var(--mantine-color-teal-light)", "-": "var(--mantine-color-red-light)", " ": "transparent" } as const;

/** Where a call stands: still running, ended with an error, or done. */
const stateOf = (call: ToolCall): "running" | "failed" | "done" => {
  if (call.result === null) return "running";
  return call.result.isError ? "failed" : "done";
};

/** A call's name with its summary after it, when it has one. */
const labelOf = (call: ToolCall): string => {
  const summary = toolSummary(call);
  return summary === "" ? call.name : `${call.name} · ${summary}`;
};

/** Seconds as 0:07 or 3:12. */
const clock = (seconds: number): string => `${String(Math.floor(seconds / MINUTE_S))}:${String(seconds % MINUTE_S).padStart(2, "0")}`;

/** The time now, ticking each second while something is running. */
const useNow = (ticking: boolean): number => {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!ticking) return undefined;
    const timer = window.setInterval(() => { setNow(Date.now()); }, SECOND_MS);
    return () => { window.clearInterval(timer); };
  }, [ticking]);
  return now;
};

/** How long a call has run, or took. */
const elapsedOf = (call: ToolCall, now: number): number => {
  const from = Date.parse(call.at);
  const to = call.result === null ? now : Date.parse(call.result.at);
  return Number.isFinite(from) && Number.isFinite(to) ? Math.max(0, Math.round((to - from) / SECOND_MS)) : 0;
};

/** A call's state in a few characters: running with its time, failed, or nothing when it ended well. */
const Standing = ({ call, now }: Readonly<{ call: ToolCall; now: number }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  if (call.result === null) {
    return (
      <Group gap={4} wrap="nowrap" data-testid="tool-running">
        <Loader size={10} />
        <Text size="xs" c="dimmed">
          {t("tools.running", { time: clock(elapsedOf(call, now)) })}
        </Text>
      </Group>
    );
  }
  if (call.result.isError) {
    return (
      <Badge size="xs" color="red" variant="light" leftSection={<IconAlertTriangle size={10} />} data-testid="tool-failed">
        {t("tools.failed")}
      </Badge>
    );
  }
  return null;
};

const Output = ({ text }: Readonly<{ text: string }>) =>
  text === "" ? null : (
    <Code block dir="ltr" style={{ maxHeight: RESULT_MAX_HEIGHT, overflow: "auto", whiteSpace: "pre-wrap", overflowWrap: "anywhere" }} data-testid="tool-output">
      {text}
    </Code>
  );

/** A call open: an edit as the lines it changes, a command with what it printed, a search with what it found. */
const Opened = ({ call }: Readonly<{ call: ToolCall }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const kind = toolKind(call);
  const result = call.result?.text ?? "";
  if (kind === "edit") {
    const edit = editOf(call.input);
    const lines = diffLines(edit.before, edit.after);
    return (
      <Stack gap={4}>
        {edit.file !== "" && <Code dir="ltr">{edit.file}</Code>}
        {lines.length > 0 && (
          <Code block dir="ltr" p={0} style={{ maxHeight: RESULT_MAX_HEIGHT, overflow: "auto" }} data-testid="tool-diff">
            {withKeys(lines, (line) => `${line.sign}${line.text}`).map(({ key, item: line }) => (
              <div key={key} data-sign={line.sign} style={{ background: DIFF_COLOURS[line.sign], whiteSpace: "pre-wrap", overflowWrap: "anywhere", paddingInline: 8 }}>
                {line.sign} {line.text}
              </div>
            ))}
          </Code>
        )}
        {call.result?.isError === true && <Output text={result} />}
      </Stack>
    );
  }
  if (kind === "command") {
    return (
      <Stack gap={4}>
        <Code block dir="ltr" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }} data-testid="tool-command">
          $ {commandOf(call.input) === "" ? call.name : commandOf(call.input)}
        </Code>
        <Output text={result} />
      </Stack>
    );
  }
  if (kind === "search") {
    const files = filesFound(result);
    return (
      <Stack gap={4}>
        <Text size="xs" data-testid="tool-query">
          {t("tools.searched")} <Code dir="ltr">{toolSummary(call)}</Code>
        </Text>
        {files.length > 0 ? (
          <Stack gap={0} data-testid="tool-files">
            {files.map((file) => (
              <Code key={file} dir="ltr" style={{ background: "transparent" }}>
                {file}
              </Code>
            ))}
          </Stack>
        ) : (
          <Output text={result} />
        )}
      </Stack>
    );
  }
  return (
    <Stack gap={4}>
      <Code block dir="ltr" style={{ maxHeight: RESULT_MAX_HEIGHT, overflow: "auto" }}>
        {JSON.stringify(call.input, null, 2)}
      </Code>
      <Output text={result} />
    </Stack>
  );
};

/**
 * The tools one stretch of the agent's work called, as much of each as the person chose to see:
 * a row of icons, a line for each, or each one open.
 */
export const ToolCalls = ({ tools, density }: Readonly<{ tools: readonly ToolCall[]; density: ToolDensity }>) => {
  const now = useNow(tools.some((call) => call.result === null));
  if (tools.length === 0) return null;
  if (density === TOOL_DENSITIES.icons) {
    return (
      <Group gap={6} data-testid="tool-calls" data-density={density}>
        {tools.map((call) => {
          const Icon = ICONS[toolKind(call)];
          const failed = call.result?.isError === true;
          return (
            <Tooltip key={call.id} label={labelOf(call)}>
              <Group gap={2} wrap="nowrap" data-testid="tool-call" data-kind={toolKind(call)} data-state={stateOf(call)} aria-label={call.name} role="img">
                {call.result === null ? <Loader size={ICON} /> : <Icon size={ICON} color={failed ? "var(--mantine-color-red-6)" : "var(--mantine-color-dimmed)"} />}
              </Group>
            </Tooltip>
          );
        })}
      </Group>
    );
  }
  return (
    <Stack gap={6} data-testid="tool-calls" data-density={density}>
      {tools.map((call) => {
        const Icon = ICONS[toolKind(call)];
        return (
          <Stack key={call.id} gap={4} data-testid="tool-call" data-kind={toolKind(call)} data-state={stateOf(call)}>
            <Group gap={6} wrap="nowrap">
              <Icon size={ICON} style={{ flex: "none" }} color="var(--mantine-color-dimmed)" />
              <Text size="xs" fw={600} style={{ flex: "none" }}>
                {call.name}
              </Text>
              <Text size="xs" c="dimmed" truncate dir="ltr" style={{ flex: 1, minWidth: 0 }}>
                {toolSummary(call)}
              </Text>
              <Standing call={call} now={now} />
            </Group>
            {density === TOOL_DENSITIES.open && <Opened call={call} />}
          </Stack>
        );
      })}
    </Stack>
  );
};
