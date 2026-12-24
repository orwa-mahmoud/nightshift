import { useOpenerFocus } from "@shared/hooks/use-return-focus";
import type { HistoryRules as Rules, HistoryRulesChange, HistoryRulesCopy } from "@contracts/templates";
import { HISTORY_RULES_ACTIONS, HISTORY_RULES_SOURCES, TEMPLATE_STANDINGS } from "@contracts/templates";
import { NAMESPACES } from "@core/constants";
import { leftToRight } from "@core/direction";
import { Alert, Badge, Button, Group, Paper, Stack, Text } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { SectionsEditor } from "@shared/catalogs/SectionsEditor";
import { useSections } from "@shared/catalogs/use-sections";
import { type BlockContext, Blocks } from "@shared/markdown/Blocks";
import { parseBlocks } from "@shared/markdown/parse";
import { Difference } from "@shared/templates/Difference";
import { ChangedSince } from "@shared/ui/ChangedSince";
import { ConfirmButton } from "@shared/ui/ConfirmButton";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { useUnsaved } from "@shared/ui/use-unsaved";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ExtraHistoryRules } from "./ExtraHistoryRules";
import { useHistoryRules, useHistoryRulesChange } from "./history-rules";

/** The rules are wrapped in their file; read here, their lines flow as paragraphs. */
const PROSE: BlockContext = { softBreaks: true };

/** What a reset does to the person's file: it is deleted, it stays, or there is none to read. */
const resetOf = (copy: HistoryRulesCopy): "gone" | "stays" | "missing" => {
  if (copy.standing === TEMPLATE_STANDINGS.missing) return "missing";
  return copy.goesWithReset ? "gone" : "stays";
};

interface CopyProps {
  readonly copy: HistoryRulesCopy;
  readonly busy: boolean;
  readonly onSeen: () => void;
}

/** How the project's own rules stand against the built-in ones, and what the two say differently once either has moved on. */
const CopyStanding = ({ copy, busy, onSeen }: Readonly<CopyProps>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const said = t(`historyRules.standing.${copy.standing}`, { path: leftToRight(copy.named), version: copy.madeFrom ?? "" });
  if (copy.standing === TEMPLATE_STANDINGS.current) {
    return (
      <Text size="xs" c="dimmed">
        {said}
      </Text>
    );
  }
  return (
    <Alert color="yellow" variant="light" data-testid="history-rules-standing" data-standing={copy.standing}>
      <Stack gap="sm">
        <Text size="sm" style={{ overflowWrap: "anywhere" }}>
          {said}
        </Text>
        {copy.difference.length > 0 && (
          <>
            <Difference lines={copy.difference} />
            <Group gap="xs">
              <Button size="compact-sm" variant="light" loading={busy} onClick={onSeen}>
                {t("historyRules.seen")}
              </Button>
              <Text size="xs" c="dimmed">
                {t("historyRules.seenHint")}
              </Text>
            </Group>
          </>
        )}
      </Stack>
    </Alert>
  );
};

/** The rules open for editing, from the ones in use. Words that are not saved are asked about before they are let go, and rules that change meanwhile are said. */
const RulesForm = ({ rules, busy, onSave, onCancel }: Readonly<{ rules: Rules; busy: boolean; onSave: (text: string) => void; onCancel: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const edited = useSections(rules.text);
  /** The rules the form started from. */
  const [from, setFrom] = useState(rules.text);
  const { setTyped, close, question } = useUnsaved(onCancel);
  const isTyped = edited.text !== from;
  useEffect(() => { setTyped(isTyped); }, [setTyped, isTyped]);
  // A save of the form's own changes the rules too.
  const changedSince = rules.text !== from && !busy;
  const startAgain = () => {
    setFrom(rules.text);
    edited.startFrom(rules.text);
  };
  if (changedSince && !isTyped) startAgain();
  const isEmpty = edited.text.trim() === "";
  return (
    <Stack gap="sm">
      {rules.source === HISTORY_RULES_SOURCES.builtIn && (
        <Text size="xs" c="dimmed">
          {t("historyRules.copyNote")}
        </Text>
      )}
      {changedSince && <ChangedSince now={rules.text} onTheirs={startAgain} onMine={() => { setFrom(rules.text); }} />}
      <SectionsEditor edited={edited} locked={busy} />
      {isEmpty && (
        <Text size="xs" c="dimmed" ta="end" role="status">
          {t("historyRules.nothing")}
        </Text>
      )}
      <Group justify="flex-end" gap="xs">
        <Button size="compact-sm" variant="default" disabled={busy} onClick={close}>
          {tCommon("actions.cancel")}
        </Button>
        <Button size="compact-sm" loading={busy} disabled={isEmpty || changedSince} onClick={() => { onSave(edited.text); }}>
          {tCommon("actions.save")}
        </Button>
      </Group>
      {question}
    </Stack>
  );
};

const RulesInUse = ({ projectId, rules }: Readonly<{ projectId: string; rules: Rules }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const failure = useFailureText();
  const change = useHistoryRulesChange(projectId);
  const [editing, setEditing] = useState(false);
  const editButton = useOpenerFocus(editing);
  const { copy, source } = rules;
  const make = (wanted: HistoryRulesChange, after: () => void = () => undefined) => { change.mutate(wanted, { onSuccess: after }); };
  return (
    <Paper withBorder radius="md" p="sm" data-testid="history-rules" data-source={source}>
      <Stack gap="sm">
        <Group justify="space-between" gap="xs">
          <Group gap="xs">
            <Text size="sm" fw={600}>
              {t("historyRules.title")}
            </Text>
            <Badge size="xs" variant="light" color={source === HISTORY_RULES_SOURCES.copy ? "blue" : "gray"}>
              {t(`historyRules.source.${source}`)}
            </Badge>
          </Group>
          {!editing && (
            <Group gap="xs">
              <Button ref={editButton} size="compact-sm" variant="light" onClick={() => { setEditing(true); }}>
                {t("historyRules.edit")}
              </Button>
              {copy !== null && (
                <ConfirmButton
                  size="compact-sm"
                  variant="light"
                  loading={change.isPending}
                  label={t("historyRules.reset")}
                  body={t(`historyRules.resetAsk.${resetOf(copy)}`, { path: leftToRight(copy.named) })}
                  onConfirm={() => { make({ action: HISTORY_RULES_ACTIONS.reset }); }}
                />
              )}
            </Group>
          )}
        </Group>
        {source === HISTORY_RULES_SOURCES.copy && <PathText path={rules.file} size="xs" c="dimmed" />}
        <Text size="xs" c="dimmed">
          {t("historyRules.limits")}
        </Text>
        {copy !== null && <CopyStanding copy={copy} busy={change.isPending} onSeen={() => { make({ action: HISTORY_RULES_ACTIONS.seen }); }} />}
        {change.error !== null && (
          <Text size="xs" c="red" role="alert">
            {failure(change.error)}
          </Text>
        )}
        {editing ? (
          <RulesForm rules={rules} busy={change.isPending} onSave={(text) => { make({ action: HISTORY_RULES_ACTIONS.save, text }, () => { setEditing(false); }); }} onCancel={() => { setEditing(false); }} />
        ) : (
          <Blocks blocks={parseBlocks(rules.text)} context={PROSE} />
        )}
      </Stack>
    </Paper>
  );
};

/**
 * The rules that say what History cleanup keeps and drops: a box for the project's extra ones, then
 * the ones they are followed on top of, in full, the built-in ones or the project's own copy, to
 * edit and to go back from. A copy made from built-in rules that have changed since says so and
 * shows how the two differ, and stays as it is.
 */
export const HistoryRules = ({ projectId }: Readonly<{ projectId: string }>) => {
  const read = useHistoryRules(projectId);
  return (
    <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
      {read.data !== undefined && (
        <Stack gap="sm">
          <ExtraHistoryRules projectId={projectId} extra={read.data.extra} />
          <RulesInUse projectId={projectId} rules={read.data} />
        </Stack>
      )}
    </QueryState>
  );
};
