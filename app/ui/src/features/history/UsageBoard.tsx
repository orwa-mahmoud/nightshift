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

/** One figure of a row, named beside it where the columns' heads have no room. */
const Figure = ({ label, dimmed = false, children }: Readonly<{ label: string; dimmed?: boolean; children: ReactNode }>) => (
  <td className={classes.figure}>
    <span className={classes.label} aria-hidden>
      {label}
    </span>
    <Text span c={dimmed ? "dimmed" : "inherit"}>
      {children}
    </Text>
  </td>
);

/** One ranked view of usage: each row's working time as a bar against the longest, then its figures. */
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
      <table className={classes.table} aria-label={title}>
        <thead>
          <tr className={classes.head}>
            <th scope="col">{nameHeader}</th>
            <th scope="col">{t("board.share")}</th>
            <th scope="col" className={classes.figure}>{t("columns.working")}</th>
            <th scope="col" className={classes.figure}>{t("columns.paused")}</th>
            <th scope="col" className={classes.figure}>{t("columns.input")}</th>
            <th scope="col" className={classes.figure}>{t("columns.output")}</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((entry) => (
            <tr key={entry.key} className={classes.row} data-testid="usage-row">
              <th scope="row" className={classes.name}>
                <Group gap={8} wrap="nowrap">
                  {entry.colour !== null && <span className={classes.dot} style={{ background: entry.colour }} />}
                  {entry.to === undefined ? (
                    <Text fw={600} truncate dir="auto" title={entry.name ?? unnamed}>
                      {entry.name ?? unnamed}
                    </Text>
                  ) : (
                    <Anchor component={Link} to={entry.to} fw={600} c="inherit" truncate dir="auto" title={entry.name ?? unnamed}>
                      {entry.name ?? unnamed}
                    </Anchor>
                  )}
                  {entry.hosts.length > 0 && (
                    <Text size="xs" c="dimmed" truncate>
                      {format.names(entry.hosts.map((host) => tAgents(`hosts.${host}`, { defaultValue: host })))}
                    </Text>
                  )}
                </Group>
              </th>
              <td className={classes.track}>
                <div className={classes.fill} style={{ width: `${String(((entry.totals.workingSeconds ?? 0) / longest) * 100)}%`, background: entry.colour ?? undefined }} />
              </td>
              <Figure label={t("columns.working")}>{format.duration(entry.totals.workingSeconds)}</Figure>
              <Figure label={t("columns.paused")} dimmed>{format.duration(entry.totals.pausedSeconds)}</Figure>
              <Figure label={t("columns.input")}>{figure(entry.totals.input)}</Figure>
              <Figure label={t("columns.output")}>{figure(entry.totals.output)}</Figure>
            </tr>
          ))}
        </tbody>
      </table>
      {footer}
    </Paper>
  );
};
