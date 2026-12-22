import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Anchor, Group, Paper, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import page from "@shared/ui/page.module.css";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconChartBar } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import classes from "./history.module.css";
import type { UsageEntry } from "./usage-views";

/** One ranked view of usage: each row's share of working time as a bar, then its figures. */
export const UsageBoard = ({ title, nameHeader, unnamed, entries, footer }: Readonly<{ title: string; nameHeader: string; unnamed: string; entries: readonly UsageEntry[]; footer?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const longest = Math.max(1, ...entries.map((entry) => entry.totals.workingSeconds ?? 0));
  const figure = (value: number | null) => (value === null ? <Text span c="dimmed">{t("notRecorded")}</Text> : format.number(value));
  return (
    <Paper className={classNames(page.board, surfaces.solid)}>
      <Group gap="xs" mb="md">
        <IconChartBar size={18} color="var(--mantine-primary-color-filled)" />
        <Text fw={600}>{title}</Text>
        <Text size="sm" c="dimmed">
          {t("board.order")}
        </Text>
      </Group>
      <div className={classes.head}>
        <span>{nameHeader}</span>
        <span>{t("board.share")}</span>
        <span className={classes.figure}>{t("columns.working")}</span>
        <span className={classes.figure}>{t("columns.paused")}</span>
        <span className={classes.figure}>{t("columns.input")}</span>
        <span className={classes.figure}>{t("columns.output")}</span>
      </div>
      {entries.map((entry) => (
        <div key={entry.key} className={classes.row} data-testid="usage-row">
          <Group gap={8} wrap="nowrap">
            {entry.colour !== null && <span className={classes.dot} style={{ background: entry.colour }} />}
            {entry.to === undefined ? (
              <Text fw={600} truncate>
                {entry.name ?? unnamed}
              </Text>
            ) : (
              <Anchor component={Link} to={entry.to} fw={600} c="inherit" truncate>
                {entry.name ?? unnamed}
              </Anchor>
            )}
            {entry.hosts.length > 0 && (
              <Text size="xs" c="dimmed" truncate>
                {entry.hosts.map((host) => tAgents(`hosts.${host}`, { defaultValue: host })).join(", ")}
              </Text>
            )}
          </Group>
          <div className={classes.track}>
            <div className={classes.fill} style={{ width: `${String(((entry.totals.workingSeconds ?? 0) / longest) * 100)}%`, background: entry.colour ?? undefined }} />
          </div>
          <Text className={classes.figure}>{format.duration(entry.totals.workingSeconds)}</Text>
          <Text className={classes.figure} c="dimmed">
            {format.duration(entry.totals.pausedSeconds)}
          </Text>
          <Text className={classes.figure}>{figure(entry.totals.input)}</Text>
          <Text className={classes.figure}>{figure(entry.totals.output)}</Text>
        </div>
      ))}
      {footer}
    </Paper>
  );
};
