import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { Anchor, Group, Paper, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { SORT_DESCENDING } from "@shared/table/row-order";
import { SortHead } from "@shared/table/SortHead";
import { type RowOrder, useRowOrder } from "@shared/table/use-row-order";
import page from "@shared/ui/page.module.css";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconChartBar } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import classes from "./usage.module.css";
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

/** The columns after the bar, each a figure. */
const FIGURES = ["working", "paused", "input", "output"] as const;
type Column = "name" | (typeof FIGURES)[number];
/** The order the rows come in. */
const LONGEST_FIRST: RowOrder<Column> = { column: "working", direction: SORT_DESCENDING };

/** One ranked view of usage: each row's working time as a bar against the longest, then its figures. The longest comes first until a head is pressed. */
export const UsageBoard = ({ title, nameHeader, unnamed, entries, footer }: Readonly<{ title: string; nameHeader: string; unnamed: string; entries: readonly UsageEntry[]; footer?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const longest = Math.max(1, ...entries.map((entry) => entry.totals.workingSeconds ?? 0));
  const { rows, order, head } = useRowOrder<UsageEntry, Column>(entries, {
    name: (entry) => entry.name ?? unnamed,
    working: ({ totals }) => totals.workingSeconds,
    paused: ({ totals }) => totals.pausedSeconds,
    input: ({ totals }) => totals.input,
    output: ({ totals }) => totals.output,
  }, LONGEST_FIRST);
  const isLongestFirst = order?.column === LONGEST_FIRST.column && order.direction === LONGEST_FIRST.direction;
  const figure = (value: number | null) => (value === null ? <Text span c="dimmed">{t("notRecorded")}</Text> : format.number(value));
  return (
    <Paper className={classNames(page.board, surfaces.solid)}>
      <Group gap="xs" mb="md">
        <IconChartBar size={18} color="var(--mantine-primary-color-filled)" />
        <Text fw={600}>{title}</Text>
        {isLongestFirst && (
          <Text size="sm" c="dimmed">
            {t("board.order")}
          </Text>
        )}
      </Group>
      <table className={classes.table} aria-label={title}>
        <thead>
          <tr className={classes.head}>
            <SortHead plain head={head("name")}>{nameHeader}</SortHead>
            <th scope="col" className={classes.share}>{t("board.share")}</th>
            {FIGURES.map((column) => (
              <SortHead key={column} plain className={classes.figure} head={head(column)}>{t(`columns.${column}`)}</SortHead>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((entry) => (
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
