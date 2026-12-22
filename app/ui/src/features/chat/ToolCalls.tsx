import { NAMESPACES } from "@core/constants";
import { Badge, Code, Group, Loader, Stack, Text, UnstyledButton } from "@mantine/core";
import { withKeys } from "@shared/ui/keys";
import { IconAlertTriangle, IconChevronRight, IconFileText, IconPencil, IconSearch, IconTerminal2, IconTool } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import classes from "./chat.module.css";
import type { ToolCall, ToolKind } from "./chat-thread";
import { commandOf, diffLines, editOf, filesFound, toolKind, toolName, toolSummary } from "./chat-thread";
import { clockOf, SECOND_MS } from "@core/time";
import { useNow } from "@shared/hooks/use-now";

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

/** Where a call stands: still running, cut off before its result came, ended with an error, or done. */
const stateOf = (call: ToolCall): "running" | "unknown" | "failed" | "done" => {
  if (call.running) return "running";
  if (call.result === null) return "unknown";
  return call.result.isError ? "failed" : "done";
};

/** How long a running call has run. */
const elapsedOf = (call: ToolCall, now: number): number => {
  const from = Date.parse(call.at);
  return Number.isFinite(from) ? Math.max(0, Math.round((now - from) / SECOND_MS)) : 0;
};

/** A call's state in a few characters: running with its time, no result, failed, or nothing when it ended well. */
const Standing = ({ call, now }: Readonly<{ call: ToolCall; now: number }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  if (call.running) {
    return (
      <Group gap={4} wrap="nowrap" data-testid="tool-running">
        <Loader size={10} />
        <Text size="xs" c="dimmed">
          {t("tools.running", { time: clockOf(elapsedOf(call, now)) })}
        </Text>
      </Group>
    );
  }
  if (call.result === null) {
    return (
      <Text size="xs" c="dimmed" style={{ flex: "none" }}>
        {t("tools.noResult")}
      </Text>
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

/** Whether a call was given anything: many tools take nothing. */
const hasInput = (input: unknown): boolean => input !== null && input !== undefined && (typeof input !== "object" || Object.keys(input).length > 0);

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
      {hasInput(call.input) && (
        <Code block dir="ltr" style={{ maxHeight: RESULT_MAX_HEIGHT, overflow: "auto" }}>
          {JSON.stringify(call.input, null, 2)}
        </Code>
      )}
      <Output text={result} />
    </Stack>
  );
};

/** One line that opens what is under it. */
const Fold = ({ line, testId, children, ...data }: Readonly<{ line: ReactNode; testId: string; children: ReactNode; "data-kind"?: ToolKind; "data-state"?: string }>) => {
  const [open, setOpen] = useState(false);
  return (
    <div data-testid={testId} {...data}>
      <UnstyledButton className={classes.fold} aria-expanded={open} onClick={() => { setOpen((was) => !was); }}>
        {line}
        <IconChevronRight size={ICON} className={classes.chevron} data-open={open} aria-hidden />
      </UnstyledButton>
      {open && <div className={classes.folded}>{children}</div>}
    </div>
  );
};

/** One call: its icon, name and what it worked on, opening to its input and result. */
const Call = ({ call, now }: Readonly<{ call: ToolCall; now: number }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const kind = toolKind(call);
  const Icon = ICONS[kind];
  const name = toolName(call.name) ?? t("tools.unnamed");
  const summary = toolSummary(call);
  return (
    <Fold
      testId="tool-call"
      data-kind={kind}
      data-state={stateOf(call)}
      line={
        <>
          <Icon size={ICON} style={{ flex: "none" }} aria-hidden />
          <Text size="xs" fw={600} truncate style={{ flex: "0 1 auto", minWidth: 0 }}>
            {name}
          </Text>
          {/* Some agents name a call after what it works on. */}
          {!name.includes(summary) && (
            <Text size="xs" truncate dir="ltr" style={{ flex: "0 100 auto", minWidth: 0 }}>
              {summary}
            </Text>
          )}
          <Standing call={call} now={now} />
        </>
      }
    >
      <Opened call={call} />
    </Fold>
  );
};

/**
 * The tools one stretch of the agent's work called: a single call is its own line, and several fold
 * into one that counts them, names the one running and says when any failed.
 */
export const ToolCalls = ({ tools }: Readonly<{ tools: readonly ToolCall[] }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const running = tools.findLast((call) => call.running);
  const now = useNow(running !== undefined);
  const [first] = tools;
  if (first === undefined) return null;
  if (tools.length === 1) return <Call call={first} now={now} />;
  const failed = tools.filter((call) => call.result?.isError === true).length;
  return (
    <Fold
      testId="tool-calls"
      line={
        <>
          <IconTool size={ICON} style={{ flex: "none" }} aria-hidden />
          <Text size="xs">{t("tools.used", { count: tools.length })}</Text>
          {failed > 0 && (
            <Badge size="xs" color="red" variant="light">
              {t("tools.failedCount", { count: failed })}
            </Badge>
          )}
          {running !== undefined && (
            <>
              <Text size="xs" truncate>
                {toolName(running.name) ?? t("tools.unnamed")}
              </Text>
              <Standing call={running} now={now} />
            </>
          )}
        </>
      }
    >
      {tools.map((call) => <Call key={call.id} call={call} now={now} />)}
    </Fold>
  );
};
