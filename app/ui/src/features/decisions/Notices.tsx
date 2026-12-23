import { NAMESPACES } from "@core/constants";
import { Badge, Button, Collapse, Group, Paper, Stack, Text, UnstyledButton } from "@mantine/core";
import { decisionKey, type ProjectDecision } from "@shared/decisions/answer";
import { NoticeLine } from "@shared/decisions/NoticeLine";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { clickCall, useCatalog } from "@shared/catalog/context";
import { useReceiptProblem } from "@shared/catalog/receipt-problem";
import { useActionClick } from "@shared/catalog/use-action-click";
import { IconChevronDown, IconInfoCircle } from "@tabler/icons-react";
import { useMutation } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { NOTICE_DISMISS } from "./DecisionActions";
import classes from "./notices.module.css";

/** How many notices show before the rest are asked for. */
const FIRST_SHOWN = 5;

/** The notices' ids, by the project each belongs to. */
const byProject = (notices: readonly ProjectDecision[]): ReadonlyMap<string, readonly string[]> => {
  const ids = new Map<string, string[]>();
  for (const notice of notices) ids.set(notice.projectId, [...(ids.get(notice.projectId) ?? []), notice.id]);
  return ids;
};

/** Dismisses notices of any number of projects with one press: whether it is under way, and the first reason one of them stayed. */
const useDismissAll = () => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failureText = useFailureText();
  const dismissing = useMutation({
    mutationFn: (notices: readonly ProjectDecision[]) => Promise.all([...byProject(notices)].map(([projectId, noticeIds]) => catalog.execute(clickCall(NOTICE_DISMISS, { projectId, noticeIds })))),
    onError: (error) => { reportError(error, NOTICE_DISMISS); },
  });
  const stayed = dismissing.data?.find((receipt) => receipt.status !== RECEIPT_STATUSES.executed);
  const problem = (): string | null => {
    if (dismissing.error !== null) return failureText(dismissing.error);
    return stayed === undefined ? null : problemOf(stayed);
  };
  return { send: dismissing.mutate, pending: dismissing.isPending, problem: problem() };
};

/**
 * The watchman's notices, apart from the decisions: folded away under their count, newest first
 * once opened, each with when it was written and where. Nothing waits on them, and each can be
 * dismissed, or all of them; its record stays.
 */
export const Notices = ({ notices, showProject }: Readonly<{ notices: readonly ProjectDecision[]; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation(NAMESPACES.common);
  const [opened, setOpened] = useState(false);
  const [all, setAll] = useState(false);
  const dismissing = useActionClick(NOTICE_DISMISS);
  const dismissingAll = useDismissAll();
  const busy = dismissing.pending || dismissingAll.pending;
  /** The notice on its way out, whose button shows it. */
  const going = dismissing.pending ? dismissing.sent?.noticeIds : undefined;
  const problem = dismissing.problem ?? dismissingAll.problem;
  const newest = useMemo(() => [...notices].sort((left, right) => right.created.localeCompare(left.created)), [notices]);
  const shown = all ? newest : newest.slice(0, FIRST_SHOWN);
  return (
    <Paper withBorder radius="md" className={classes.panel} data-testid="decision-notices">
      <UnstyledButton className={classes.header} onClick={() => { setOpened(!opened); }} aria-expanded={opened}>
        <Group justify="space-between" wrap="nowrap" gap="sm">
          <Group gap="sm" wrap="nowrap">
            <IconInfoCircle size={18} color="var(--mantine-color-dimmed)" />
            <Stack gap={0}>
              <Group gap={6}>
                <Text fw={600} size="sm">{t("notices")}</Text>
                <Badge variant="light" color="gray" size="sm">{notices.length}</Badge>
              </Group>
              <Text size="xs" c="dimmed">{t("noticesHint")}</Text>
            </Stack>
          </Group>
          <IconChevronDown size={18} className={classes.chevron} data-opened={opened} aria-hidden />
        </Group>
      </UnstyledButton>
      <Collapse expanded={opened}>
        <Stack gap={0} className={classes.list}>
          {shown.map((notice) => (
            <div key={decisionKey(notice)} className={classes.row}>
              <NoticeLine
                notice={notice}
                where={[showProject ? notice.projectName : "", notice.shift]}
                action={
                  <Button variant="subtle" size="compact-xs" style={{ flex: "none" }} loading={Array.isArray(going) && going.includes(notice.id)} disabled={busy} onClick={() => { dismissing.send({ projectId: notice.projectId, noticeIds: [notice.id] }); }}>
                    {t("noticeDismiss")}
                  </Button>
                }
              />
            </div>
          ))}
          {problem !== null && <Text size="xs" c="red" role="alert" px="md">{problem}</Text>}
          <Group justify="center" p="xs">
            {newest.length > FIRST_SHOWN && (
              <Button variant="subtle" size="xs" onClick={() => { setAll(!all); }}>
                {all ? tCommon("longText.less") : tCommon("longText.all", { count: newest.length })}
              </Button>
            )}
            {newest.length > 1 && (
              <Button variant="subtle" size="xs" loading={dismissingAll.pending} disabled={busy} onClick={() => { dismissingAll.send(newest); }}>
                {t("noticesDismissAll")}
              </Button>
            )}
          </Group>
        </Stack>
      </Collapse>
    </Paper>
  );
};
