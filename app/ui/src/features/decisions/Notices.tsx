import { NAMESPACES } from "@core/constants";
import { Badge, Button, Collapse, Group, Paper, Stack, Text, UnstyledButton } from "@mantine/core";
import { decisionKey, type ProjectDecision } from "@shared/decisions/answer";
import { NoticeLine } from "@shared/decisions/NoticeLine";
import { useActionClick } from "@shared/catalog/use-action-click";
import { IconChevronDown, IconInfoCircle } from "@tabler/icons-react";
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

/**
 * The watchman's notices, apart from the decisions: folded away under their count, newest first
 * once opened, each with when it was written and where. Nothing waits on them, and each can be
 * dismissed, or all of them; its record stays.
 */
export const Notices = ({ notices, showProject }: Readonly<{ notices: readonly ProjectDecision[]; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const [opened, setOpened] = useState(false);
  const [all, setAll] = useState(false);
  const dismissing = useActionClick(NOTICE_DISMISS);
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
                  <Button variant="subtle" size="compact-xs" style={{ flex: "none" }} disabled={dismissing.pending} onClick={() => { dismissing.send({ projectId: notice.projectId, noticeIds: [notice.id] }); }}>
                    {t("noticeDismiss")}
                  </Button>
                }
              />
            </div>
          ))}
          {dismissing.problem !== null && <Text size="xs" c="red" role="alert" px="md">{dismissing.problem}</Text>}
          <Group justify="center" p="xs">
            {newest.length > FIRST_SHOWN && (
              <Button variant="subtle" size="xs" onClick={() => { setAll(!all); }}>
                {all ? t("noticesFewer") : t("noticesAll", { count: newest.length })}
              </Button>
            )}
            {newest.length > 1 && (
              <Button variant="subtle" size="xs" loading={dismissing.pending} onClick={() => { for (const [projectId, noticeIds] of byProject(newest)) dismissing.send({ projectId, noticeIds }); }}>
                {t("noticesDismissAll")}
              </Button>
            )}
          </Group>
        </Stack>
      </Collapse>
    </Paper>
  );
};
