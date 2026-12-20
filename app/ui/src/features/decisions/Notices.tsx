import { NAMESPACES } from "@core/constants";
import { Badge, Button, Collapse, Group, Paper, Stack, Text, UnstyledButton } from "@mantine/core";
import { decisionKey, type ProjectDecision } from "@shared/decisions/answer";
import { useFormat } from "@shared/format";
import { Inlines } from "@shared/markdown/Blocks";
import { parseInline } from "@shared/markdown/parse";
import { IconChevronDown, IconInfoCircle } from "@tabler/icons-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import classes from "./notices.module.css";

/** How many notices show before the rest are asked for. */
const FIRST_SHOWN = 5;

/** The tag and time a notice's title opens with, which the list shows as its own date. */
const NOTICE_LEAD = /^\[notice\]\s*(?:\d{4}-\d{2}-\d{2}[^—]*—\s*)?/i;

/** What a notice says, without the tag and time its title opens with. */
export const noticeMessage = (title: string): string => {
  const message = title.replace(NOTICE_LEAD, "");
  return message.charAt(0).toLocaleUpperCase() + message.slice(1);
};

/**
 * The watchman's notices, apart from the decisions: folded away under their count, newest first
 * once opened, each with when it was written and where. Nothing waits on them.
 */
export const Notices = ({ notices, showProject }: Readonly<{ notices: readonly ProjectDecision[]; showProject: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const format = useFormat();
  const [opened, setOpened] = useState(false);
  const [all, setAll] = useState(false);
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
            <div key={decisionKey(notice)} className={classes.row} data-testid="decision-notice">
              <Text size="sm" className={classes.message}>
                <Inlines inline={parseInline(noticeMessage(notice.title))} />
              </Text>
              <Text size="xs" c="dimmed">
                {[notice.created === "" ? null : format.dateTime(notice.created), showProject ? notice.projectName : null, notice.shift === "" ? null : notice.shift].filter((part) => part !== null).join(" · ")}
              </Text>
            </div>
          ))}
          {newest.length > FIRST_SHOWN && (
            <Group justify="center" p="xs">
              <Button variant="subtle" size="xs" onClick={() => { setAll(!all); }}>
                {all ? t("noticesFewer") : t("noticesAll", { count: newest.length })}
              </Button>
            </Group>
          )}
        </Stack>
      </Collapse>
    </Paper>
  );
};
