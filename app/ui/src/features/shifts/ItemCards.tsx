import type { ColumnInput } from "@adapttable/mantine";
import { type CarriedRecord, ITEM_STATES, SHIFT_STATES, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { lineCell, wordsCell } from "@shared/table/cells";
import { StateView } from "@shared/ui/StateView";
import { type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { AgentsAtWork } from "./AgentsAtWork";
import type { AtWork } from "./at-work";
import { figureAt, useAgentName } from "./floor/agent-name";
import type { Cast } from "./floor/cast";
import { useWorkerName } from "./floor/FloorGlance";
import { crewOf, type ShiftPace } from "./shift-insights";
import { departuresOf, useDepartureWords } from "./floor/departures";
import { ItemStanding, standingColour } from "./ItemStanding";
import type { ListView } from "./list-view";
import { movedItems } from "./moved-work";
import classes from "./shift.module.css";

/** One agent on an item, as a small chip in its model's colour. */
const Chip = ({ label, colour }: Readonly<{ label: string; colour: string }>) => (
  <span className={classes.chip}>
    <span className={classes.chipDot} style={{ background: colour }} />
    {label}
  </span>
);

/** The chips of an item: who works on it now; once nobody does, every agent that did; before that, who it is meant for. */
export const useChips = (shift: ShiftDetail, cast: Cast) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const workerName = useWorkerName();
  const agentName = useAgentName(cast);
  const chip = (key: string, model: string | null, host: string, role?: string) => ({
    key,
    label: [...(role === undefined ? [] : [role]), ...(model === null ? [] : [modelNameOf(model) ?? t("modelNotRecorded")]), tAgents(`hosts.${host}`, { defaultValue: host })].join(" · "),
    colour: modelColourOf(model ?? host),
  });
  const alone = shift.agents.length === 0 && shift.items.every((item) => item.builder === null);
  return (item: ShiftItem, work: AtWork) => {
    const now = work.agents.map((worker) => ({
      key: worker.id,
      label: [workerName(worker), agentName(worker, Number.MAX_SAFE_INTEGER)].filter((part) => part !== null).join(" · "),
      colour: figureAt(cast, worker, Number.MAX_SAFE_INTEGER)?.colour ?? modelColourOf(""),
    }));
    if (now.length > 0) return now;
    const worked = shift.agents.filter((agent) => agent.itemId === item.id).flatMap((agent) => {
      const role = workerName(agent);
      return agent.models.map((model) => chip(`${agent.id}-${model.model}`, model.model, model.host, role));
    });
    if (worked.length > 0) return worked;
    if (item.state === ITEM_STATES.open && item.builder !== null) return [chip("planned", item.builder.model ?? null, item.builder.host)];
    // One left to the Coordinator names it where others work too; alone, it would be on every card.
    if (alone) return [];
    const own = shift.models.find((model) => crewOf(shift)[0]?.hosts.includes(model.host));
    return own === undefined ? [] : [chip("planned", own.model, own.host)];
  };
};

/** The part of a shift's work that is for one item. No record says which item a subagent it does not name is for. */
export const workOn = (work: AtWork, item: ShiftItem): AtWork => ({ ...work, agents: work.agents.filter((worker) => worker.itemId === item.id), subagents: 0 });

/** Since when an item is worked; none where nobody works on it: its shift does not run, or its agent is gone, however far it got. */
export const workedSince = (shift: ShiftDetail, work: AtWork, pace: ShiftPace, itemId: string): string | undefined =>
  shift.state === SHIFT_STATES.armed && !work.dropped.has(itemId) ? pace.workingSince.get(itemId) : undefined;

/** One item of the list, with what its card and its row both show. */
interface ItemRow {
  readonly item: ShiftItem;
  readonly draft: CarriedRecord | undefined;
  readonly work: AtWork;
  readonly chips: ReturnType<ReturnType<typeof useChips>>;
  /** The time it was worked, as its receipt records it, or the item it is counted with. */
  readonly time: string;
  readonly seconds: number | undefined;
  readonly since: string | undefined;
  readonly handovers: readonly string[];
}

/** One item as a card: its state or the draft it became, who worked it and its own time; a click opens its receipt. */
const ItemCard = ({ projectId, row }: Readonly<{ projectId: string; row: ItemRow }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { item, draft, work, chips, time, since, handovers } = row;
  const working = item.state === ITEM_STATES.open && since !== undefined;
  return (
    <Stack gap={6} data-testid="shift-item" data-receipt={item.receiptId === null ? "none" : "some"} style={{ borderInlineStart: `3px solid var(--mantine-color-${standingColour({ item, draft, working })}-6)`, paddingInlineStart: 8 }}>
      <Group justify="space-between">
        <Text size="xs" c="dimmed">
          {item.number}
        </Text>
        <ItemStanding projectId={projectId} item={item} draft={draft} working={working} />
      </Group>
      {/* The receipt a card opens says the whole title; a card that opens nothing says it itself. */}
      <CardTitle size="sm" fw={500} opens={item.receiptId !== null} {...(item.receiptId === null ? {} : { lineClamp: 2 })}>
        <InlineText text={item.title} />
      </CardTitle>
      <Group gap={6} wrap="wrap">
        {chips.map(({ key, label, colour: chipColour }) => (
          <Chip key={key} label={label} colour={chipColour} />
        ))}
        <Text size="xs" c="dimmed" ms="auto">
          {working ? t("item.since", { time: format.time(since) }) : time}
        </Text>
      </Group>
      {/* One agent is named by its chip; several are counted by role as well. */}
      {work.agents.length > 1 && <AgentsAtWork work={work} />}
      {handovers.map((line) => (
        <Text key={line} size="xs" c="dimmed" data-testid="item-handover">
          {line}
        </Text>
      ))}
    </Stack>
  );
};

/** An item of the list as a card. */
const itemCard = (projectId: string) => (row: ItemRow): ReactNode => <ItemCard projectId={projectId} row={row} />;

/** An item's state in the table. */
const standingCell = (projectId: string) => ({ item, draft, since }: ItemRow): ReactNode => (
  <ItemStanding projectId={projectId} item={item} draft={draft} working={item.state === ITEM_STATES.open && since !== undefined} />
);

/** A shift's items in the order of its list, as cards or as a table. */
export const ItemCards = ({ projectId, shift, work, cast, timeline, pace, layout, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; work: AtWork; cast: Cast; timeline: TimelineResponse | undefined; pace: ShiftPace; layout: ListView; onOpen: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const words = useDepartureWords();
  const changes = useMemo(() => (timeline === undefined ? null : departuresOf(shift, timeline)), [shift, timeline]);
  const chipsOf = useChips(shift, cast);
  const drafts = movedItems(shift);
  const receipts = new Map(shift.receipts.map((receipt) => [receipt.itemId, receipt]));
  const timeOf = (item: ShiftItem): string => {
    const receipt = receipts.get(item.id);
    if (receipt?.countedWith === undefined) return format.duration(receipt?.workingSeconds);
    if (receipt.workingSeconds === undefined) return t("countedWith", { item: receipt.countedWith });
    return t("restCountedWith", { time: format.duration(receipt.workingSeconds), item: receipt.countedWith });
  };
  const rows = useMemo<ItemRow[]>(
    () =>
      shift.items.map((item) => ({
        item,
        draft: drafts.get(item.id),
        work: workOn(work, item),
        chips: chipsOf(item, workOn(work, item)),
        time: timeOf(item),
        seconds: receipts.get(item.id)?.workingSeconds,
        since: workedSince(shift, work, pace, item.id),
        handovers: changes === null ? [] : changes.departures.filter((departure) => departure.itemId === item.id).map((departure) => words(departure, changes.cast, item.number)),
      })),
    [shift, drafts, work, chipsOf, pace, changes, words],
  );
  const columns = useMemo<ColumnInput<ItemRow>[]>(
    () => [
      { key: "number", header: t("listColumns.number"), sortable: true, sortValue: (row) => row.item.number, accessor: (row) => String(row.item.number) },
      { key: "title", header: t("listColumns.title"), sortable: true, sortValue: (row) => row.item.title, accessor: wordsCell((row: ItemRow) => row.item.title, 220) },
      {
        key: "state",
        header: t("columns.state"),
        sortable: true,
        sortValue: (row) => row.item.state,
        accessor: standingCell(projectId),
      },
      { key: "who", header: t("listColumns.who"), sortable: true, sortValue: (row) => row.chips.map((chip) => chip.label).join(", "), accessor: lineCell((row: ItemRow) => row.chips.map((chip) => chip.label).join(", ")) },
      {
        key: "time",
        header: t("listColumns.time"),
        sortable: true,
        sortValue: (row) => row.seconds ?? -1,
        accessor: (row) => (row.item.state === ITEM_STATES.open && row.since !== undefined ? t("item.since", { time: format.time(row.since) }) : row.time),
      },
    ],
    [format, projectId, t],
  );
  if (shift.items.length === 0) return <StateView state={{ kind: "empty", message: t("noItems") }} />;
  return (
    <CatalogTable<ItemRow>
      tableId={`shift-items-${shift.id}`}
      label={t("sections.items")}
      rows={rows}
      rowKey={(row) => row.item.id}
      onRowClick={(row) => {
        if (row.item.receiptId !== null) onOpen(row.item.receiptId);
      }}
      columns={columns}
      card={itemCard(projectId)}
      toolsIn="list"
      layout={layout}
    />
  );
};
