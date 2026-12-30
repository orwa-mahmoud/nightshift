import { folderOf } from "@core/path-names";
import { useListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import type { ReceiptLink, ShiftDetail, ShiftItem, SnagEntry } from "@contracts/shifts";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { ITEM_STATES, RECEIPT_KINDS, SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Anchor, Box, Group, Paper, Stack, Text } from "@mantine/core";
import { GUIDE_TARGET_ATTRIBUTE, guideTarget } from "@shared/delegation/guidance";
import { useFormat } from "@shared/format";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks, plainWords } from "@shared/markdown/parse";
import { useReceipt } from "@shared/records/api";
import { useReceiptLabel } from "@shared/records/receipt-label";
import { linkedPath, MARKDOWN_FILE, recordLinks } from "@shared/records/paths";
import { ReceiptView } from "@shared/records/ReceiptView";
import type { RecordEntry } from "@shared/records/RecordReader";
import { OpenFileLink, RecordReader } from "@shared/records/RecordReader";
import { ShiftLogView } from "@shared/records/ShiftLogView";
import { SummaryCards } from "@shared/records/SummaryCards";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { lineCell, momentCell, NAME_WIDTH, nameCell, wordsCell } from "@shared/table/cells";
import { withKeys } from "@shared/ui/keys";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { memo, type ReactNode, useMemo } from "react";
import { useTranslation } from "react-i18next";
import type { AtWork } from "./at-work";
import type { Cast } from "./floor/cast";
import { itemsNamed } from "./item-records";
import { useChips, useReceiptAgent, workedSince, workOn } from "./item-facts";
import { ItemStanding } from "./ItemStanding";
import type { ListView } from "./list-view";
import { tokensOf } from "./receipt-tokens";
import { evidenceGroups, receiptOrder } from "./shift-evidence";
import type { ShiftPace } from "./shift-insights";

/** Whether the item this receipt is about still has work ahead: its record has no end yet. */
const unfinished = (shift: ShiftDetail, receipt: ReceiptLink): boolean => {
  const item = shift.items.find((one) => one.id === receipt.itemId);
  return item?.state === ITEM_STATES.open && item.closing === null;
};

/** Whether that item is being worked: nobody works on one whose shift does not run. */
const atWork = (shift: ShiftDetail, receipt: ReceiptLink): boolean => shift.state === SHIFT_STATES.armed && unfinished(shift, receipt);

/** A receipt's time and usage in words. Without a figure: the item its work is counted with, nothing while its first stretch goes on, or that nothing was recorded. */
const useFigures = (shift: ShiftDetail) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const without = (receipt: ReceiptLink): string => {
    if (receipt.countedWith !== undefined) return t("countedWith", { item: receipt.countedWith });
    return atWork(shift, receipt) && receipt.workingSeconds === undefined ? "" : t("notRecorded");
  };
  return {
    time: (receipt: ReceiptLink): string => {
      if (receipt.workingSeconds === undefined) return without(receipt);
      const time = format.duration(receipt.workingSeconds);
      if (receipt.countedWith !== undefined) return t("restCountedWith", { time, item: receipt.countedWith });
      return unfinished(shift, receipt) ? t("receiptCard.soFar", { time }) : time;
    },
    usage: (receipt: ReceiptLink): string => {
      const tokens = tokensOf(receipt.tokens);
      return tokens === undefined ? without(receipt) : t("receiptCard.usage", { tokens: format.compact(tokens) });
    },
  };
};

/** One receipt as a card: its item, its state, who worked it, when, how long, its usage, and the evidence kept for it by name. */
const ReceiptCard = ({ projectId, shift, receipt, evidence }: Readonly<{ projectId: string; shift: ShiftDetail; receipt: ReceiptLink; evidence: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const labelOf = useReceiptLabel();
  const item = shift.items.find((one) => one.id === receipt.itemId);
  const working = atWork(shift, receipt);
  const missing = t("notRecorded");
  const receiptAgent = useReceiptAgent();
  const figures = useFigures(shift);
  const said = [...new Set([figures.time(receipt), figures.usage(receipt)])].filter((words) => words !== "").join(" · ");
  return (
    <Stack gap={6} data-testid="receipt-row" {...{ [GUIDE_TARGET_ATTRIBUTE]: guideTarget(DESTINATION_KINDS.receipt, receipt.id) }}>
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle size="sm" fw={500}>
          <InlineText text={labelOf(shift, receipt)} />
        </CardTitle>
        {item !== undefined && <ItemStanding projectId={projectId} item={item} draft={undefined} working={working} />}
      </Group>
      <Text size="xs" c="dimmed">{receipt.agent === undefined ? missing : receiptAgent(receipt.agent)}</Text>
      <Text size="xs" c="dimmed">
        {receipt.startedAt === undefined ? missing : t("receiptCard.started", { when: format.dateTime(receipt.startedAt) })}
        {!unfinished(shift, receipt) && ` · ${receipt.endedAt === undefined ? missing : t("receiptCard.ended", { when: format.dateTime(receipt.endedAt) })}`}
      </Text>
      {said !== "" && <Text size="xs" c="dimmed">{said}</Text>}
      {evidence !== "" && <Text size="xs" c="dimmed" lineClamp={2} title={evidence} style={{ overflowWrap: "anywhere" }} data-testid="receipt-evidence">{t("receiptCard.evidence", { names: evidence })}</Text>}
    </Stack>
  );
};

/** Draws a receipt of the shift as its card. */
const receiptCard = (projectId: string, shift: ShiftDetail, evidence: ReadonlyMap<string, string>) => (receipt: ReceiptLink): ReactNode => (
  <ReceiptCard projectId={projectId} shift={shift} receipt={receipt} evidence={evidence.get(receipt.id) ?? ""} />
);

/** The shift's receipts in reading order, each opening in full view. */
export const ReceiptList = ({ shift, projectId, work, cast, pace, layout, onLayout, onOpen }: Readonly<{ shift: ShiftDetail; projectId: string; work: AtWork; cast: Cast; pace: ShiftPace; layout: ListView; onLayout: (view: string) => void; onOpen: (receiptId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const labelOf = useReceiptLabel();
  const chipsOf = useChips(shift, cast);
  // The file of an item being worked names nobody until a stretch of it ends; the shift knows who is on it.
  const rows = useMemo(
    () =>
      receiptOrder(shift).map((receipt) => {
        const item = shift.items.find((one) => one.id === receipt.itemId);
        const since = item === undefined ? undefined : workedSince(shift, work, pace, item.id);
        if (item === undefined || since === undefined || !atWork(shift, receipt)) return receipt;
        const own = workOn(work, item);
        const who = own.agents.length === 0 ? "" : chipsOf(item, own).map((chip) => chip.label).join(", ");
        return { ...receipt, startedAt: receipt.startedAt ?? since, ...(who === "" || receipt.agent !== undefined ? {} : { agent: who }) };
      }),
    [shift, work, pace, chipsOf],
  );
  const evidence = useMemo(
    () => new Map(evidenceGroups(shift).flatMap(({ receipt, files }) => (receipt === null ? [] : [[receipt.id, files.map((file) => file.name).join(", ")]]))),
    [shift],
  );
  const missing = t("notRecorded");
  const receiptAgent = useReceiptAgent();
  const figures = useFigures(shift);
  const stateOf = (receipt: ReceiptLink): string => {
    const item = shift.items.find((one) => one.id === receipt.itemId);
    if (item === undefined) return receipt.kind === RECEIPT_KINDS.morning ? t("receipt.morning") : t("receiptCard.page");
    if (item.closing !== null) return t(`closings.${item.closing}`);
    return atWork(shift, receipt) ? t("item.working") : t(`item.${item.state}`);
  };
  const columns = useMemo<ColumnInput<ReceiptLink>[]>(
    () => [
      { key: "item", header: t("listColumns.item"), sortable: true, sortValue: (receipt) => rows.indexOf(receipt), accessor: nameCell((receipt: ReceiptLink) => labelOf(shift, receipt)) },
      { key: "state", header: t("listColumns.state"), sortable: true, sortValue: stateOf, accessor: lineCell(stateOf) },
      { key: "agent", header: t("listColumns.agent"), sortable: true, sortValue: (receipt) => receipt.agent ?? null, accessor: lineCell((receipt: ReceiptLink) => (receipt.agent === undefined ? missing : receiptAgent(receipt.agent))) },
      { key: "started", header: t("listColumns.started"), sortable: true, sortValue: (receipt) => receipt.startedAt ?? null, accessor: momentCell((receipt: ReceiptLink) => (receipt.startedAt === undefined ? missing : format.dateTime(receipt.startedAt))) },
      {
        key: "ended",
        header: t("listColumns.ended"),
        sortable: true,
        sortValue: (receipt) => (unfinished(shift, receipt) ? null : (receipt.endedAt ?? null)),
        accessor: momentCell((receipt: ReceiptLink) => {
          if (unfinished(shift, receipt)) return "";
          return receipt.endedAt === undefined ? missing : format.dateTime(receipt.endedAt);
        }),
      },
      {
        key: "time",
        align: "end",
        header: t("listColumns.time"),
        sortable: true,
        sortValue: (receipt) => receipt.workingSeconds ?? null,
        accessor: lineCell(figures.time),
      },
      {
        key: "usage",
        align: "end",
        header: t("listColumns.usage"),
        sortable: true,
        sortValue: (receipt) => tokensOf(receipt.tokens) ?? null,
        accessor: lineCell(figures.usage),
      },
      ...(evidence.size === 0 ? [] : [{ key: "evidence", header: t("sections.evidence"), sortable: true, sortValue: (receipt: ReceiptLink) => evidence.get(receipt.id) ?? null, accessor: wordsCell((receipt: ReceiptLink) => evidence.get(receipt.id) ?? "", NAME_WIDTH) }]),
    ],
    [format, labelOf, missing, receiptAgent, rows, shift, t, figures, evidence],
  );
  return (
    <Section>
      {rows.length === 0 ? <Text c="dimmed">{t("none")}</Text> : (
        <CatalogTable<ReceiptLink>
          tableId={`shift-receipts-${shift.id}`}
          label={t("sections.receipts")}
          rows={rows}
          rowKey={(receipt) => receipt.id}
          onRowClick={(receipt) => { onOpen(receipt.id); }}
          columns={columns}
          card={receiptCard(projectId, shift, evidence)}
          toolsIn="list"
          layout={layout}
          onLayout={onLayout}
        />
      )}
    </Section>
  );
};

/** One page of the shift's receipts folder that is no item's receipt, such as the morning page, read and laid out for what it is. */
export const ReceiptRecord = ({ projectId, shift, receiptId, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; receiptId: string; onOpen: (receiptId: string) => void }>) => {
  const receipt = useReceipt(projectId, shift.id, receiptId);
  const data = receipt.data;
  const folder = data === undefined ? "" : folderOf(data.path);
  const pageContext = useMemo<BlockContext>(
    () => ({
      softBreaks: true,
      link: (href) => {
        const path = href.replace(/^\.\//, "");
        if (!MARKDOWN_FILE.test(path)) return null;
        const sibling = path.replace(MARKDOWN_FILE, "");
        if (shift.receipts.some((entry) => entry.id === sibling)) return { onClick: () => { onOpen(sibling); } };
        const named = linkedPath(`${folder}/`, path);
        return named === null ? null : { file: { projectId, path: named } };
      },
    }),
    [shift.receipts, projectId, folder, onOpen],
  );
  return (
    <QueryState isPending={receipt.isPending} error={receipt.error} hasData={data !== undefined} onRetry={() => void receipt.refetch()}>
      {data !== undefined &&
        (data.kind === RECEIPT_KINDS.receipt ? (
          <ReceiptView projectId={projectId} shiftId={shift.id} receipt={data} shift={shift} onOpenReceipt={onOpen} />
        ) : (
          <SummaryCards markdown={data.markdown} context={pageContext} />
        ))}
    </QueryState>
  );
};

/** The shift's logs a reader opens: its snag log and its shift log. */
export const LOG_RECORDS = { snags: "snags", shiftLog: "shift-log" } as const;
export type LogRecord = (typeof LOG_RECORDS)[keyof typeof LOG_RECORDS];

/** One finding as a card: what was found, the evidence, how it was settled or that it is open, its date and the items it names. A long night logs hundreds, and only one that changed is read and drawn again. */
const SnagCard = memo(function SnagCard({ projectId, entry, links, itemsOf }: Readonly<{ projectId: string; entry: SnagEntry; links: BlockContext; /** The way to each item it names; none where the list stands in that item's own window. */ itemsOf: (entry: SnagEntry) => ReactNode }>) {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { title, evidence, disposition, day } = entry;
  return (
    <Stack gap="xs" data-testid="snag-card">
      <CardTitle fw={600} lineClamp={4} opens={false}>
        <InlineText text={title} />
      </CardTitle>
      {evidence !== "" && <Blocks blocks={parseBlocks(evidence)} context={links} />}
      <Text size="xs" c="dimmed">{disposition === null ? t("findingCard.open") : <InlineText text={disposition} context={links} />}</Text>
      {day !== "" && <Text size="xs" c="dimmed">{t("findingCard.found", { when: format.calendarDate(day) })}</Text>}
      {itemsOf(entry)}
      <OpenFileLink projectId={projectId} path={entry.path} />
    </Stack>
  );
});

/** The items a finding names, each opening its own window. */
const ItemsNamed = ({ entry, items, onOpenItem }: Readonly<{ entry: SnagEntry; items: readonly ShiftItem[]; onOpenItem: (itemId: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const named = itemsNamed(entry, items);
  if (named.length === 0) return null;
  return (
    <Group gap="sm">
      {named.map(({ id, number }) => (
        <Anchor key={id} component="button" type="button" size="xs" onClick={() => { onOpenItem(id); }}>
          {t("floor.item", { number })}
        </Anchor>
      ))}
    </Group>
  );
};

/** The items a finding of the list names. */
const itemsCell = (items: readonly ShiftItem[], onOpenItem: (itemId: string) => void) => (entry: SnagEntry): ReactNode => <ItemsNamed entry={entry} items={items} onOpenItem={onOpenItem} />;

/** A finding of the list as a card. */
const snagCard = (projectId: string, links: BlockContext, itemsOf: (entry: SnagEntry) => ReactNode) => (entry: SnagEntry): ReactNode => <SnagCard projectId={projectId} entry={entry} links={links} itemsOf={itemsOf} />;

const NO_ITEMS = (): ReactNode => null;

/** A finding's evidence in the table. */
const evidenceCell = (links: BlockContext) => ({ evidence }: SnagEntry): ReactNode =>
  evidence === "" ? "" : (
    <Box miw={320}>
      <Blocks blocks={parseBlocks(evidence)} context={links} />
    </Box>
  );

const NO_ENTRIES: readonly SnagEntry[] = [];

interface SnagsProps {
  readonly projectId: string;
  readonly shift: ShiftDetail;
  /** The findings to show; every one the shift logged when left out. */
  readonly only?: readonly SnagEntry[];
  readonly onOpenItem?: ((itemId: string) => void) | undefined;
  readonly layout?: ListView;
  readonly onLayout?: (view: string) => void;
}

/** The file a snag is written in, to open. */
const fileCell = (projectId: string) => ({ path }: SnagEntry): ReactNode => <OpenFileLink projectId={projectId} path={path} />;

/** The snags a shift logged, as cards or as a table. */
export const Snags = ({ projectId, shift, only, onOpenItem, layout, onLayout }: Readonly<SnagsProps>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const entries = only ?? shift.snags?.entries ?? NO_ENTRIES;
  const itemsOf = useMemo(() => (onOpenItem === undefined ? NO_ITEMS : itemsCell(shift.items, onOpenItem)), [shift.items, onOpenItem]);
  const path = shift.snags?.path ?? null;
  const links = useMemo(() => recordLinks(projectId, path), [projectId, path]);
  const shared = useListColumns();
  const columns = useMemo<ColumnInput<SnagEntry>[]>(
    () => [
      { key: "finding", header: shared.name, sortable: true, sortValue: (entry) => entry.title, accessor: nameCell((entry: SnagEntry) => entry.title) },
      { key: "evidence", header: t("listColumns.evidence"), sortable: true, sortValue: (entry) => entry.evidence || null, accessor: evidenceCell(links) },
      { key: "settled", header: t("listColumns.settled"), sortable: true, sortValue: (entry) => entry.disposition ?? null, accessor: wordsCell((entry: SnagEntry) => (entry.disposition === null ? t("findingCard.open") : plainWords(entry.disposition)), 160) },
      shared.created({ at: (entry) => entry.day, cell: lineCell((entry: SnagEntry) => (entry.day === "" ? "" : format.calendarDate(entry.day))) }),
      { key: "items", header: t("sections.items"), accessor: itemsOf },
      { key: "file", header: t("listColumns.file"), accessor: fileCell(projectId) },
    ],
    [format, links, itemsOf, projectId, shared, t],
  );
  // Two entries can read the same, so a row's key is not its text alone.
  const keys = useMemo(() => new Map(withKeys(entries, (entry) => entry.text).map(({ key, item }) => [item, key])), [entries]);
  if (entries.length === 0) {
    return <Text c="dimmed">{t("none")}</Text>;
  }
  if (layout === undefined) {
    return (
      <Stack gap="xs" data-testid="shift-snags">
        {withKeys(entries, (entry) => entry.text).map(({ key, item: entry }) => (
          <Paper key={key} withBorder radius="md" p="sm">
            <SnagCard projectId={projectId} entry={entry} links={links} itemsOf={itemsOf} />
          </Paper>
        ))}
      </Stack>
    );
  }
  return (
    <div data-testid="shift-snags">
      <CatalogTable<SnagEntry>
        tableId={`shift-findings-${shift.id}`}
        label={t("sections.snags")}
        rows={entries}
        rowKey={(entry) => keys.get(entry) ?? entry.text}
        columns={columns}
        card={snagCard(projectId, links, itemsOf)}
        toolsIn="list"
        layout={layout}
        {...(onLayout === undefined ? {} : { onLayout })}
      />
    </div>
  );
};

/** The shift's findings or its shift log, filling the screen; each is read on its own, so neither leads to the other. */
export const LogReader = ({ projectId, shift, open, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; open: LogRecord | null; onOpen: (record: LogRecord | null) => void }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const entries = useMemo<readonly RecordEntry[]>(
    () => [
      ...(shift.snags === null ? [] : [{ key: LOG_RECORDS.snags, title: t("sections.snags"), filePath: shift.snags.path, render: () => <Snags projectId={projectId} shift={shift} /> }]),
      ...(shift.shiftLog === null ? [] : [{ key: LOG_RECORDS.shiftLog, title: t("sections.log"), filePath: shift.shiftLog.path, render: () => <ShiftLogView lines={shift.shiftLog?.lines ?? []} /> }]),
    ],
    [shift, t],
  );
  return <RecordReader projectId={projectId} entries={entries.filter((entry) => entry.key === open)} place="" openKey={open} onOpen={(key) => { onOpen(key === null ? null : (key as LogRecord)); }} />;
};
