import { useListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import type { CarriedRecord, ItemReviewRounds, ShiftDetail, ShiftItem } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { momentCell, nameCell, wordsCell } from "@shared/table/cells";
import { numberedTitle } from "@shared/records/receipt-label";
import { InSectionBar } from "@shared/ui/SectionBar";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { AgentsAtWork } from "./AgentsAtWork";
import type { AtWork } from "./at-work";
import type { Cast } from "./floor/cast";
import { type ItemFacts, useItemFacts } from "./item-facts";
import type { ShiftPace } from "./shift-insights";
import { departuresOf, useDepartureWords } from "./floor/departures";
import { reviewsOfItem, RoundNow } from "./ItemReviews";
import { AddItem } from "./AddItem";
import { canChangeList } from "./item-changes";
import { canMarkItems, ItemMark } from "./ItemMark";
import { ItemMenu } from "./ItemMenu";
import { laterKind, LaterRibbon } from "./LaterRibbon";
import { ItemStanding, standingColour } from "./ItemStanding";
import type { ListView } from "./list-view";
import { movedItems } from "./moved-work";
import classes from "./shift.module.css";

/** The least room who worked an item takes, and what it used, in pixels: each goes on over a second line rather than widen the table. */
const WHO_WIDTH = 110;
const TIME_WIDTH = 90;
const USAGE_WIDTH = 60;

/** One agent on an item, as a small chip in its model's colour. */
const Chip = ({ label, colour }: Readonly<{ label: string; colour: string }>) => (
  <span className={classes.chip}>
    <span className={classes.chipDot} style={{ background: colour }} />
    {label}
  </span>
);

/** One item of the list, with what its card and its row both show. */
interface ItemRow extends ItemFacts {
  readonly item: ShiftItem;
  readonly draft: CarriedRecord | undefined;
  readonly handovers: readonly string[];
  /** The rounds of review it had; undefined before the first. */
  readonly rounds: ItemReviewRounds | undefined;
}

/** One item as a card: its state or the draft it became, who worked it, when, its own time and its tokens; a click opens the item. */
const ItemCard = ({ projectId, shift, at, row }: Readonly<{ projectId: string; shift: ShiftDetail; /** Who works on the shift now. */ at: AtWork; row: ItemRow }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { item, draft, work, chips, who, working, started, startedAt, endedAt, time, tokens, handovers, rounds } = row;
  const whenSaid = (): string => {
    if (startedAt !== undefined && endedAt !== undefined) return format.range(startedAt, endedAt);
    if (startedAt !== undefined) return t("receiptCard.started", { when: format.dateTime(startedAt) });
    return endedAt === undefined ? "" : t("receiptCard.ended", { when: format.dateTime(endedAt) });
  };
  const when = whenSaid();
  const figures = [...(time === "" ? [] : [time]), ...(tokens === undefined ? [] : [t("receiptCard.usage", { tokens: format.compact(tokens) })])];
  return (
    <Stack gap={6} data-testid="shift-item" className={classes.itemCard} data-ribbon={laterKind(item) !== null} style={{ borderInlineStart: `3px solid var(--mantine-color-${standingColour({ item, draft, working })}-6)`, paddingInlineStart: 8 }}>
      <LaterRibbon item={item} />
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle size="sm" fw={500}>
          <InlineText text={numberedTitle(item)} />
        </CardTitle>
        <Group gap={4} wrap="nowrap" style={{ flex: "none" }}>
          <ItemStanding projectId={projectId} item={item} draft={draft} working={working} started={started} />
          <ItemMenu projectId={projectId} shift={shift} item={item} work={at} />
        </Group>
      </Group>
      {chips.length > 0 && (
        <Group gap={6} wrap="wrap">
          {chips.map(({ key, label, colour: chipColour }) => (
            <Chip key={key} label={label} colour={chipColour} />
          ))}
        </Group>
      )}
      {chips.length === 0 && who !== "" && <Text size="xs" c="dimmed">{who}</Text>}
      {when !== "" && <Text size="xs" c="dimmed">{when}</Text>}
      {figures.length > 0 && <Text size="xs" c="dimmed">{figures.join(" · ")}</Text>}
      {rounds !== undefined && <RoundNow all={rounds} />}
      {/* One agent is named by its chip; several are counted by role as well. */}
      {work.agents.length > 1 && <AgentsAtWork work={work} />}
      {handovers.map((line) => (
        <Text key={line} size="xs" c="dimmed" data-testid="item-handover">
          {line}
        </Text>
      ))}
      <ItemMark shift={shift} item={item} />
    </Stack>
  );
};

/** An item of the list as a card. */
const itemCard = (projectId: string, shift: ShiftDetail, at: AtWork) => (row: ItemRow): ReactNode => <ItemCard projectId={projectId} shift={shift} at={at} row={row} />;

/** An item's state in the table. */
const standingCell = (projectId: string) => (row: ItemRow): ReactNode => (
  <ItemStanding projectId={projectId} item={row.item} draft={row.draft} working={row.working} started={row.started} />
);

/** What the owner can do with an item, in the table. */
const actionsCell = (projectId: string, shift: ShiftDetail, at: AtWork) => (row: ItemRow): ReactNode => (
  <Group gap={4} wrap="nowrap">
    <ItemMark shift={shift} item={row.item} />
    <ItemMenu projectId={projectId} shift={shift} item={row.item} work={at} />
  </Group>
);

/** A shift's items in the order of its list, as cards or as a table. */
export const ItemCards = ({ projectId, shift, work, cast, timeline, pace, layout, onLayout, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; work: AtWork; cast: Cast; timeline: TimelineResponse | undefined; pace: ShiftPace; layout: ListView; onLayout: (view: string) => void; onOpen: (itemId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tCommon } = useTranslation();
  const format = useFormat();
  const words = useDepartureWords();
  const changes = useMemo(() => (timeline === undefined ? null : departuresOf(shift, timeline)), [shift, timeline]);
  const factsOf = useItemFacts({ shift, work, pace, cast });
  const drafts = movedItems(shift);
  const rows = useMemo<ItemRow[]>(
    () =>
      shift.items.map((item) => ({
        ...factsOf(item),
        item,
        draft: drafts.get(item.id),
        rounds: reviewsOfItem(shift, item).rounds,
        handovers: changes === null ? [] : changes.departures.filter((departure) => departure.itemId === item.id).map((departure) => words(departure, changes.cast, item.number)),
      })),
    [shift, drafts, factsOf, changes, words],
  );
  const { name } = useListColumns();
  const columns = useMemo<ColumnInput<ItemRow>[]>(
    () => [
      { key: "number", header: t("listColumns.number"), sortable: true, sortValue: (row) => row.item.number, accessor: (row) => String(row.item.number) },
      { key: "title", header: name, sortable: true, sortValue: (row) => row.item.title, accessor: nameCell((row: ItemRow) => row.item.title) },
      {
        key: "state",
        header: t("columns.state"),
        sortable: true,
        sortValue: (row) => row.item.state,
        accessor: standingCell(projectId),
      },
      { key: "who", header: t("listColumns.who"), sortable: true, sortValue: (row) => row.who || null, accessor: nameCell((row: ItemRow) => row.who, WHO_WIDTH) },
      { key: "started", header: t("listColumns.started"), sortable: true, sortValue: (row) => row.startedAt ?? null, accessor: momentCell((row: ItemRow) => (row.startedAt === undefined ? "" : format.dateTime(row.startedAt))) },
      { key: "ended", header: t("listColumns.ended"), sortable: true, sortValue: (row) => row.endedAt ?? null, accessor: momentCell((row: ItemRow) => (row.endedAt === undefined ? "" : format.dateTime(row.endedAt))) },
      {
        key: "time",
        align: "end",
        header: t("listColumns.time"),
        sortable: true,
        sortValue: (row) => row.seconds ?? null,
        // Time counted with another item is a sentence that names it, so it takes two lines at most; its window has it whole.
        accessor: wordsCell((row: ItemRow) => row.time, TIME_WIDTH),
      },
      { key: "usage", align: "end", header: t("listColumns.usage"), sortable: true, sortValue: (row) => row.tokens ?? null, accessor: nameCell((row: ItemRow) => (row.tokens === undefined ? "" : t("receiptCard.usage", { tokens: format.compact(row.tokens) })), USAGE_WIDTH) },
      ...(canMarkItems(shift) || canChangeList(shift) ? [{ key: "actions", header: tCommon("columns.actions"), accessor: actionsCell(projectId, shift, work) }] : []),
    ],
    [format, projectId, shift, work, name, t, tCommon],
  );
  const add = <AddItem projectId={projectId} shift={shift} />;
  if (shift.items.length === 0) return <><InSectionBar alone={add}>{add}</InSectionBar><StateView state={{ kind: "empty", message: t("noItems") }} /></>;
  return (
    <CatalogTable<ItemRow>
      tableId={`shift-items-${shift.id}`}
      label={t("sections.items")}
      rows={rows}
      rowKey={(row) => row.item.id}
      onRowClick={(row) => { onOpen(row.item.id); }}
      columns={columns}
      card={itemCard(projectId, shift, work)}
      toolsIn="list"
      layout={layout}
      onLayout={onLayout}
      adds={add}
    />
  );
};
