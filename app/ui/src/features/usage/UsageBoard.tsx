import { useListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import { LAYOUT, NAMESPACES } from "@core/constants";
import { Anchor, Group, Stack, Text } from "@mantine/core";
import { useMediaQuery } from "@mantine/hooks";
import { Figure, Figures } from "@shared/computer-use/Figure";
import { useFormat } from "@shared/format";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell, NAME_WIDTH } from "@shared/table/cells";
import { SORT_DESCENDING } from "@shared/table/row-order";
import { type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import classes from "./usage.module.css";
import { cacheOf, type UsageEntry } from "./usage-views";

/** The columns after the bar, each a figure. */
const FIGURES = ["working", "paused", "input", "cache", "output", "reasoning"] as const;
type FigureColumn = (typeof FIGURES)[number];

const FIGURE_OF: Readonly<Record<FigureColumn, (entry: UsageEntry) => number | null>> = {
  working: ({ totals }) => totals.workingSeconds,
  paused: ({ totals }) => totals.pausedSeconds,
  input: ({ totals }) => totals.input,
  cache: ({ totals }) => cacheOf(totals),
  output: ({ totals }) => totals.output,
  reasoning: ({ totals }) => totals.reasoning,
};

/** Whose usage a row is: its name, leading to its page where it has one, and the agents it ran in. */
const Name = ({ entry, unnamed }: Readonly<{ entry: UsageEntry; unnamed: string }>) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const format = useFormat();
  const name = entry.name ?? unnamed;
  const text = { size: "sm", fw: 600, dir: "auto", miw: NAME_WIDTH, style: { overflowWrap: "anywhere" } } as const;
  return (
    <Group gap={8} wrap="nowrap" miw={0}>
      {entry.colour !== null && <span className={classes.dot} style={{ background: entry.colour }} />}
      {entry.to === undefined ? <Text {...text}>{name}</Text> : <Anchor component={Link} to={entry.to} c="inherit" {...text}>{name}</Anchor>}
      {entry.hosts.length > 0 && (
        <Text size="xs" c="dimmed" fw={400} truncate>
          {format.names(entry.hosts.map((host) => t(`hosts.${host}`, { defaultValue: host })))}
        </Text>
      )}
    </Group>
  );
};

/** A row's working time as a bar against the longest. */
const Share = ({ entry, longest }: Readonly<{ entry: UsageEntry; longest: number }>) => (
  <div className={classes.track}>
    <div className={classes.fill} style={{ width: `${String(((entry.totals.workingSeconds ?? 0) / longest) * 100)}%`, background: entry.colour ?? undefined }} />
  </div>
);

/** The cells of a row's name and of its bar. */
const nameCell = (unnamed: string) => (entry: UsageEntry): ReactNode => <Name entry={entry} unnamed={unnamed} />;
const shareCell = (longest: number) => (entry: UsageEntry): ReactNode => <Share entry={entry} longest={longest} />;

/** One ranked view of usage: each row's working time as a bar against the longest, then its figures. The longest comes first until a head is pressed. On a phone each row is a card. */
export const UsageBoard = ({ tableId, title, unnamed, entries, footer }: Readonly<{ tableId: string; title: string; unnamed: string; entries: readonly UsageEntry[]; footer?: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.usage);
  const format = useFormat();
  const phone = useMediaQuery(`(max-width: ${String(LAYOUT.phoneMaxWidth)}px)`);
  const longest = Math.max(1, ...entries.map((entry) => entry.totals.workingSeconds ?? 0));
  const say = useMemo(() => {
    const count = (value: number | null) => (value === null ? t("notRecorded") : format.compact(value));
    return { working: format.duration, paused: format.duration, input: count, cache: count, output: count, reasoning: count };
  }, [t, format]);
  const { name } = useListColumns();
  const columns = useMemo<ColumnInput<UsageEntry>[]>(
    () => [
      { key: "name", header: name, sortable: true, sortValue: (entry) => entry.name ?? unnamed, accessor: nameCell(unnamed) },
      { key: "share", header: t("board.share"), accessor: shareCell(longest) },
      ...FIGURES.map((column) => ({
        key: column,
        header: t(`columns.${column}`),
        sortable: true,
        sortValue: FIGURE_OF[column],
        align: "end" as const,
        accessor: lineCell((entry: UsageEntry) => say[column](FIGURE_OF[column](entry)), (entry) => column === "paused" || FIGURE_OF[column](entry) === null),
      })),
    ],
    [name, unnamed, t, longest, say],
  );
  const card = (entry: UsageEntry) => (
    <Stack gap="xs">
      <Name entry={entry} unnamed={unnamed} />
      <Share entry={entry} longest={longest} />
      <Figures>
        {FIGURES.map((column) => <Figure key={column} label={t(`columns.${column}`)} words={say[column](FIGURE_OF[column](entry))} unread={FIGURE_OF[column](entry) === null} />)}
      </Figures>
    </Stack>
  );
  const startOrder = useMemo(() => ({ column: "working", direction: SORT_DESCENDING, columns: ["name", ...FIGURES], note: t("board.order") }), [t]);
  return (
    <Stack gap="sm">
      <CatalogTable<UsageEntry> tableId={tableId} title={title} startOrder={startOrder} label={title} rows={entries} rowKey={(entry) => entry.key} columns={columns} card={card} layout={phone ? "cards" : "table"} highestFirst={FIGURES} />
      {footer}
    </Stack>
  );
};
