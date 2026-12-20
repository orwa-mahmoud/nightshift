import type { AttachRecordRequest, RecordAttachment } from "@contracts/chat";
import { RECORD_ATTACHMENTS } from "@contracts/chat";
import type { ShiftDetail } from "@contracts/shifts";
import { AGENT_ROLES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Loader, Menu, ScrollArea, Text, Tooltip } from "@mantine/core";
import { useProjectRuns } from "@shared/decisions/ask-owner";
import { decisionsQuery } from "@shared/decisions/use-open-decisions";
import { usePlans } from "@shared/plans/use-plans";
import { runQuery } from "@shared/records/api";
import { IconFileText } from "@tabler/icons-react";
import { useQueries, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

/** The tallest the list of records grows before it scrolls. */
const MENU_HEIGHT = 360;

/** A kind's records are a fieldset for their name, without the box a fieldset draws. */
const FIELDSET_RESET = { border: 0, margin: 0, padding: 0, minWidth: 0 } as const;

/** One record the menu offers: what it is called, and what attaching it asks for. */
export interface RecordChoice {
  readonly key: string;
  readonly label: string;
  readonly request: AttachRecordRequest;
}

/** The last part of a record's path, which is what a person calls the file. */
const fileName = (path: string): string => path.slice(path.lastIndexOf("/") + 1);

/** A run's receipts, evidence and shift log, each by its path inside the project as the run's own screen names it. */
const runChoices = (run: ShiftDetail, named: (run: string, name: string) => string) => {
  const title = run.title === "" ? run.id : run.title;
  const choice = (record: RecordAttachment, path: string, label: string): RecordChoice => ({ key: `${record}:${path}`, label, request: { record, path } });
  return {
    receipts: run.receipts.map((receipt) => choice(RECORD_ATTACHMENTS.receipt, receipt.path, named(title, fileName(receipt.path)))),
    evidence: run.evidence.map((evidence) => choice(RECORD_ATTACHMENTS.evidence, evidence.path, named(title, fileName(evidence.path)))),
    shiftLog: run.shiftLog === null ? [] : [choice(RECORD_ATTACHMENTS.shiftLog, run.shiftLog.path, title)],
  };
};

/**
 * The project's records, read only while the menu is open: its decisions and plans, and the
 * receipts, evidence and shift log of the run the conversation is bound to, or of each live run.
 */
const useRecordChoices = (projectId: string, shiftId: string | null, open: boolean) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const runs = useProjectRuns(open && shiftId === null ? projectId : null);
  const shiftIds = shiftId === null ? (runs.data?.shifts ?? []).filter((run) => run.role === AGENT_ROLES.coordinator && run.archive === null).map((run) => run.id) : [shiftId];
  const details = useQueries({ queries: shiftIds.map((id) => ({ ...runQuery(projectId, id), enabled: open })) });
  const decisions = useQuery({ ...decisionsQuery(projectId), enabled: open });
  const plans = usePlans(projectId, open);
  const named = (run: string, name: string) => t("attachments.records.inRun", { run, name });
  const fromRuns = details.flatMap((detail) => (detail.data === undefined ? [] : [runChoices(detail.data, named)]));
  const groups: Record<RecordAttachment, RecordChoice[]> = {
    [RECORD_ATTACHMENTS.receipt]: fromRuns.flatMap((run) => run.receipts),
    [RECORD_ATTACHMENTS.decision]: (decisions.data?.decisions ?? [])
      .filter((decision) => !decision.archived)
      .map((decision) => ({ key: `decision:${decision.path}`, label: decision.title, request: { record: RECORD_ATTACHMENTS.decision, path: decision.path } })),
    [RECORD_ATTACHMENTS.plan]: (plans.data?.plans ?? []).flatMap((plan) => (plan.path === null ? [] : [{ key: `plan:${plan.path}`, label: plan.name, request: { record: RECORD_ATTACHMENTS.plan, path: plan.path } }])),
    [RECORD_ATTACHMENTS.evidence]: fromRuns.flatMap((run) => run.evidence),
    [RECORD_ATTACHMENTS.shiftLog]: fromRuns.flatMap((run) => run.shiftLog),
  };
  const pending = runs.isLoading || details.some((detail) => detail.isLoading) || decisions.isLoading || plans.isLoading;
  const failed = runs.isError || details.some((detail) => detail.isError) || decisions.isError || plans.isError;
  return { groups, pending, failed };
};

interface Props {
  readonly projectId: string;
  /** The run the conversation is bound to; null offers the records of each live run. */
  readonly shiftId: string | null;
  readonly onPick: (choice: RecordChoice) => void;
  readonly disabled?: boolean;
}

/** One click attaches one of the project's records, listed by kind. */
export const RecordMenu = ({ projectId, shiftId, onPick, disabled = false }: Readonly<Props>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const [open, setOpen] = useState(false);
  const { groups, pending, failed } = useRecordChoices(projectId, shiftId, open);
  const filled = Object.values(RECORD_ATTACHMENTS).filter((record) => groups[record].length > 0);
  return (
    <Menu opened={open} onChange={setOpen} position="top-end" withinPortal>
      <Menu.Target>
        <Tooltip label={t("attachments.attachRecord")}>
          <ActionIcon variant="subtle" color="gray" size="lg" aria-label={t("attachments.attachRecord")} disabled={disabled}>
            <IconFileText size={18} />
          </ActionIcon>
        </Tooltip>
      </Menu.Target>
      <Menu.Dropdown data-testid="record-menu">
        <ScrollArea.Autosize mah={MENU_HEIGHT} type="auto">
          {filled.map((record) => (
            <fieldset key={record} aria-label={t(`attachments.records.${record}`)} style={FIELDSET_RESET}>
              <Menu.Label>{t(`attachments.records.${record}`)}</Menu.Label>
              {groups[record].map((choice) => (
                <Menu.Item key={choice.key} onClick={() => { onPick(choice); }}>
                  <Text size="sm" truncate maw={320} dir="auto">
                    {choice.label}
                  </Text>
                </Menu.Item>
              ))}
            </fieldset>
          ))}
          {pending && (
            <Menu.Label>
              <Loader size={10} /> {t("attachments.records.loading")}
            </Menu.Label>
          )}
          {failed && (
            <Text size="xs" c="red" px="sm" py={4} role="alert">
              {t("attachments.records.failed")}
            </Text>
          )}
          {!pending && !failed && filled.length === 0 && (
            <Text size="xs" c="dimmed" px="sm" py={4}>
              {t("attachments.records.none")}
            </Text>
          )}
        </ScrollArea.Autosize>
      </Menu.Dropdown>
    </Menu>
  );
};
