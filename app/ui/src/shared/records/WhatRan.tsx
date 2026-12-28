import type { CommandAttempt, CommandGroup, CommandOutcome, ReceiptCommands } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { characterCount } from "@core/cut-text";
import { isoOfEpoch } from "@core/time";
import { Alert, Badge, Box, Button, Code, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { Folded } from "@shared/ui/Folded";
import { StateView } from "@shared/ui/StateView";
import { IconAlertTriangle } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { useCommandOutput, useReceiptCommands } from "./api";

const OUTCOME_COLOURS: Readonly<Record<CommandOutcome, string>> = {
  passed: "teal",
  failed: "red",
  stopped: "orange",
  unknown: "gray",
};

/** How the failing tests moved from one whole report to the next; null unless both attempts carry one. */
const changeOf = (before: CommandAttempt | undefined, after: CommandAttempt) => {
  if (before?.failedTests == null || after.failedTests === null) return null;
  const was = new Set(before.failedTests);
  const now = new Set(after.failedTests);
  return {
    appeared: after.failedTests.filter((name) => !was.has(name)),
    cleared: before.failedTests.filter((name) => !now.has(name)),
    persisted: after.failedTests.filter((name) => was.has(name)),
  };
};

const Names = ({ label, names }: Readonly<{ label: string; names: readonly string[] }>) =>
  names.length === 0 ? null : (
    <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>
      {label}{" "}
      {names.map((name) => (
        <Code key={name} me={4}>
          {name}
        </Code>
      ))}
    </Text>
  );

/** One command's output, fetched a portion at a time once someone asks for it. */
const Output = ({ projectId, shiftId, call }: Readonly<{ projectId: string; shiftId: string; call: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const output = useCommandOutput(projectId, shiftId, call);
  if (output.isPending) return <Text size="xs" c="dimmed">{t("receipt.ran.loading")}</Text>;
  if (output.data === undefined) return <StateView state={{ kind: "failed", message: t("receipt.ran.unread"), onRetry: () => void output.refetch() }} />;
  const { pages } = output.data;
  const first = pages[0];
  if (!first?.available) {
    return (
      <Text size="xs" c="dimmed" data-testid="command-output-unavailable">
        {t("receipt.ran.unavailable")}
      </Text>
    );
  }
  const text = pages.map((page) => page.text).join("");
  return (
    <Stack gap={4}>
      {first.cutByHost && <Text size="xs" c="dimmed">{t("receipt.ran.cutByHost")}</Text>}
      <Code block data-testid="command-output" style={{ maxHeight: "24rem", overflow: "auto", whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
        {text}
      </Code>
      {output.hasNextPage && (
        <Group gap="xs">
          <Button size="compact-xs" variant="subtle" loading={output.isFetchingNextPage} onClick={() => void output.fetchNextPage()}>
            {t("receipt.ran.more")}
          </Button>
          <Text size="xs" c="dimmed">
            {t("receipt.ran.shown", { shown: format.number(characterCount(text)), total: format.number(first.total) })}
          </Text>
          {output.isFetchNextPageError && (
            <Text size="xs" c="red" role="alert">
              {t("receipt.ran.unread")}
            </Text>
          )}
        </Group>
      )}
    </Stack>
  );
};

const Attempt = ({ attempt, before, projectId, shiftId }: Readonly<{ attempt: CommandAttempt; before: CommandAttempt | undefined; projectId: string; shiftId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const [open, setOpen] = useState(false);
  const change = changeOf(before, attempt);
  return (
    <Stack gap={2} data-testid="command-attempt" data-outcome={attempt.outcome}>
      <Group gap="xs" wrap="nowrap" align="flex-start">
        <Badge size="xs" variant="light" color={OUTCOME_COLOURS[attempt.outcome]} style={{ flex: "none" }}>
          {t(`receipt.ran.outcomes.${attempt.outcome}`)}
          {attempt.exit !== null && attempt.exit !== 0 ? ` · ${t("receipt.ran.exit", { code: attempt.exit })}` : ""}
        </Badge>
        <Text size="xs" c="dimmed" style={{ flex: "none" }}>
          {format.dateTime(isoOfEpoch(attempt.at))}
        </Text>
        <Text size="xs" style={{ overflowWrap: "anywhere", flex: 1 }}>
          <bdi>{attempt.result}</bdi>
        </Text>
        {attempt.call !== "" && (
          <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-expanded={open} onClick={() => { setOpen((was) => !was); }}>
            {open ? t("receipt.ran.hideOutput") : t("receipt.ran.showOutput")}
          </Button>
        )}
      </Group>
      {change === null ? (
        <Names label={t("receipt.ran.failing")} names={attempt.failedTests ?? []} />
      ) : (
        <>
          <Names label={t("receipt.ran.appeared")} names={change.appeared} />
          <Names label={t("receipt.ran.cleared")} names={change.cleared} />
          <Names label={t("receipt.ran.persisted")} names={change.persisted} />
        </>
      )}
      {open && <Output projectId={projectId} shiftId={shiftId} call={attempt.call} />}
    </Stack>
  );
};

const CommandCard = ({ group, projectId, shiftId }: Readonly<{ group: CommandGroup; projectId: string; shiftId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [open, setOpen] = useState(false);
  const last = group.attempts.at(-1);
  if (last === undefined) return null;
  const earlierFailures = group.attempts.slice(0, -1).filter((attempt) => attempt.outcome === "failed").length;
  const shownAttempts = open ? group.attempts : [last];
  return (
    <Stack gap={4} data-testid="command-group" data-outcome={last.outcome}>
      <Group gap="xs" wrap="nowrap" align="flex-start">
        <Badge variant="light" color={OUTCOME_COLOURS[last.outcome]} style={{ flex: "none" }}>
          {t(`receipt.ran.outcomes.${last.outcome}`)}
        </Badge>
        <Code style={{ overflowWrap: "anywhere", flex: 1 }}>{group.shown}</Code>
        {group.scope !== "" && (
          <Text size="xs" c="dimmed" style={{ flex: "none" }}>
            {t("receipt.ran.in", { scope: group.scope })}
          </Text>
        )}
        {group.attempts.length > 1 && (
          <Button size="compact-xs" variant="subtle" style={{ flex: "none" }} aria-expanded={open} onClick={() => { setOpen((was) => !was); }}>
            {t("receipt.ran.attempts", { count: group.attempts.length })}
          </Button>
        )}
      </Group>
      {earlierFailures > 0 && last.outcome === "passed" && (
        <Text size="xs" c="dimmed">
          {t("receipt.ran.afterFailures", { count: earlierFailures })}
        </Text>
      )}
      <Stack gap={6} ps="md">
        {shownAttempts.map((attempt, index) => (
          <Attempt key={`${String(attempt.at)}-${attempt.call}`} attempt={attempt} before={open ? group.attempts[index - 1] : group.attempts.at(-2)} projectId={projectId} shiftId={shiftId} />
        ))}
      </Stack>
    </Stack>
  );
};

/** How many commands are read at a glance; the rest of a longer list wait behind a click. */
const FIRST_COMMANDS = 20;

const endedBadly = (group: CommandGroup): boolean => {
  const last = group.attempts.at(-1);
  return last?.outcome === "failed" || last?.outcome === "stopped";
};

/** The commands in the order they ran; a list too long for one glance opens with those that ended badly. */
const inReadingOrder = (groups: readonly CommandGroup[]): readonly CommandGroup[] =>
  groups.length > FIRST_COMMANDS ? [...groups.filter(endedBadly), ...groups.filter((group) => !endedBadly(group))] : groups;

/**
 * The commands the agent's host reported for an item: each command once, how it stands, its
 * attempts on request, and a command's output only when someone asks for it.
 */
const Commands = ({ projectId, shiftId, commands }: Readonly<{ projectId: string; shiftId: string; commands: ReceiptCommands }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap="sm" data-testid="what-ran">
      <Text size="xs" c="dimmed">
        {t("receipt.ran.note")}
      </Text>
      {commands.discrepancies.map((found) => (
        <Alert key={`${found.shown}-${found.claim}`} color="yellow" variant="light" icon={<IconAlertTriangle size={16} />} data-testid="command-discrepancy">
          <Text size="sm">{t("receipt.ran.discrepancy", { command: found.shown, outcome: t(`receipt.ran.outcomes.${found.observed}`) })}</Text>
          <Text size="xs" c="dimmed">
            {found.claim}
          </Text>
        </Alert>
      ))}
      <Folded items={inReadingOrder(commands.groups)} rows={FIRST_COMMANDS}>
        {(group) => <CommandCard key={`${group.scope}\n${group.shown}`} group={group} projectId={projectId} shiftId={shiftId} />}
      </Folded>
    </Stack>
  );
};

interface Props {
  readonly projectId: string;
  readonly shiftId: string;
  readonly receiptId: string;
  readonly written: ReactNode;
}

/** What the records hold of an item's commands, or `written`, the receipt's own words, where they hold none. */
export const RecordedCommands = ({ projectId, shiftId, receiptId, written }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const commands = useReceiptCommands(projectId, shiftId, receiptId);
  if (commands.isPending) return <Text size="xs" c="dimmed">{t("receipt.ran.loading")}</Text>;
  if (commands.data === undefined || commands.data.groups.length === 0) return written;
  return <Commands projectId={projectId} shiftId={shiftId} commands={commands.data} />;
};

/** The commands that ran for an item, closed until someone asks: a long item runs hundreds. */
export const WhatRan = (props: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const [open, setOpen] = useState(false);
  return (
    <Stack gap="sm" align="flex-start">
      <Button size="compact-sm" variant="subtle" aria-expanded={open} onClick={() => { setOpen((was) => !was); }}>
        {open ? t("receipt.ran.hide") : t("receipt.ran.show")}
      </Button>
      {open && (
        <Box w="100%">
          <RecordedCommands {...props} />
        </Box>
      )}
    </Stack>
  );
};
