import type { ColumnInput } from "@adapttable/mantine";
import type { EvidenceLink, ReceiptDocument, ReceiptLink, ShiftDetail, SnagEntry, TokenCount } from "@contracts/shifts";
import { DESTINATION_KINDS } from "@contracts/delegation";
import { ITEM_STATES, RECEIPT_KINDS, SHIFT_PATHS, SHIFT_STATES } from "@contracts/shifts";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Box, Button, Group, Paper, SimpleGrid, Stack, Text } from "@mantine/core";
import { GUIDE_TARGET_ATTRIBUTE, guideTarget } from "@shared/delegation/guidance";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useFormat } from "@shared/format";
import type { BlockContext } from "@shared/markdown/Blocks";
import { Blocks } from "@shared/markdown/Blocks";
import { InlineText } from "@shared/markdown/InlineText";
import { parseBlocks, sectionKey } from "@shared/markdown/parse";
import { useReceipt } from "@shared/records/api";
import { entriesOfBlocks, type EvidenceEntry } from "@shared/records/evidence-entries";
import { EvidenceViewer } from "@shared/records/EvidenceViewer";
import { useReceiptLabel } from "@shared/records/receipt-label";
import { RECEIPT_SECTIONS, receiptParts } from "@shared/records/receipt-parts";
import { linkedPath, MARKDOWN_FILE, recordFileUrl, recordLinks } from "@shared/records/paths";
import { ReceiptView } from "@shared/records/ReceiptView";
import type { RecordEntry } from "@shared/records/RecordReader";
import { RecordReader } from "@shared/records/RecordReader";
import { ShiftLogView } from "@shared/records/ShiftLogView";
import { SummaryCards } from "@shared/records/SummaryCards";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { lineCell, wordsCell } from "@shared/table/cells";
import { withKeys } from "@shared/ui/keys";
import { WHOLE_TITLE } from "@shared/ui/whole-title";
import { PathText } from "@shared/ui/PathText";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { useQueries } from "@tanstack/react-query";
import { memo, type ReactNode, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { AtWork } from "./at-work";
import type { Cast } from "./floor/cast";
import { useChips, workedSince, workOn } from "./ItemCards";
import { ItemStanding } from "./ItemStanding";
import type { ListView } from "./list-view";
import type { ShiftPace } from "./shift-insights";

/**
 * A shift's receipts in the order a person reads them: each item's receipt in item order, then
 * receipts that belong to no item, then the morning pages and the shift's other pages.
 */
const receiptOrder = (shift: ShiftDetail): readonly ReceiptLink[] => {
  const place = new Map(shift.items.map((item, index) => [item.id, index]));
  const rank = (receipt: ReceiptLink): number => {
    if (receipt.kind === RECEIPT_KINDS.morning) return shift.items.length + 1;
    if (receipt.kind === RECEIPT_KINDS.page) return shift.items.length + 2;
    return receipt.itemId === null ? shift.items.length : (place.get(receipt.itemId) ?? shift.items.length);
  };
  return shift.receipts.toSorted((left, right) => rank(left) - rank(right) || left.id.localeCompare(right.id));
};

/** A receipt's evidence: the files in the folder named after it, which may have no receipt of its own. */
interface EvidenceGroup {
  readonly folder: string;
  readonly receipt: ReceiptLink | null;
  readonly files: readonly EvidenceLink[];
}

/** The shift's evidence by the receipt whose folder holds it, in the receipts' order; other folders after. */
export const evidenceGroups = (shift: ShiftDetail): readonly EvidenceGroup[] => {
  const byFolder = new Map<string, EvidenceLink[]>();
  for (const file of shift.evidence) {
    const folder = file.path.slice(0, Math.max(file.path.lastIndexOf("/"), 0));
    byFolder.set(folder, [...(byFolder.get(folder) ?? []), file]);
  }
  const ordered = receiptOrder(shift);
  const receiptOf = (folder: string) => ordered.find((receipt) => receipt.path === `${folder}.md`) ?? null;
  const rank = (group: EvidenceGroup) => (group.receipt === null ? ordered.length : ordered.indexOf(group.receipt));
  return [...byFolder.entries()].map(([folder, files]) => ({ folder, receipt: receiptOf(folder), files })).toSorted((a, b) => rank(a) - rank(b));
};

/** The evidence section of one receipt, or nothing when the receipt has none. */
const evidenceBlocksOf = (markdown: string) => receiptParts(markdown).sections.find((section) => sectionKey(section.heading) === RECEIPT_SECTIONS.evidence)?.blocks ?? [];

/** Every receipt's viewable evidence, in the receipts' reading order, each entry naming its item. */
const entriesOfShift = (shift: ShiftDetail, documents: readonly ReceiptDocument[], labelOf: (shift: ShiftDetail, receipt: ReceiptLink) => string): EvidenceEntry[] => {
  const byId = new Map(documents.map((document) => [document.id, document]));
  return receiptOrder(shift).flatMap((receipt) => {
    const document = byId.get(receipt.id);
    if (document === undefined) return [];
    return entriesOfBlocks(evidenceBlocksOf(document.markdown), { item: labelOf(shift, receipt), receiptId: receipt.id });
  });
};

/** Loads every receipt only after the person asks, then opens the viewer over the shift's evidence. */
const AllEvidence = ({ projectId, shift }: Readonly<{ projectId: string; shift: ShiftDetail }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const labelOf = useReceiptLabel();
  const [asked, setAsked] = useState(false);
  const [openIndex, setOpenIndex] = useState<number | null>(null);
  const ordered = receiptOrder(shift);
  const queries = useQueries({
    queries: ordered.map((receipt) => ({
      queryKey: QUERY_KEYS.receipt(projectId, shift.id, receipt.id),
      queryFn: ({ signal }: { signal: AbortSignal }) => getJson<ReceiptDocument>(fillPath(SHIFT_PATHS.receipt, { projectId, shiftId: shift.id, receiptId: receipt.id }), signal),
      enabled: asked,
    })),
  });
  const pending = asked && queries.some((query) => query.isPending);
  const unread = asked && !pending && queries.some((query) => query.isError) && (
    <Text size="sm" c="orange" role="alert" data-testid="all-evidence-unread">{t("receipt.evidence.unread")}</Text>
  );
  const documents = queries.flatMap((query) => (query.data === undefined ? [] : [query.data]));
  const entries = asked && !pending ? entriesOfShift(shift, documents, labelOf) : [];
  const open = () => {
    setAsked(true);
    setOpenIndex(0);
  };
  if (asked && !pending && entries.length === 0 && openIndex !== null) {
    return (
      <>
        <Button variant="light" size="xs" style={{ alignSelf: "flex-start" }} onClick={open} data-testid="all-evidence">
          {t("receipt.evidence.all")}
        </Button>
        {unread || <Text size="sm" c="dimmed" role="status">{t("receipt.evidence.empty")}</Text>}
      </>
    );
  }
  return (
    <>
      <Button variant="light" size="xs" style={{ alignSelf: "flex-start" }} onClick={open} loading={pending} data-testid="all-evidence">
        {pending ? t("receipt.evidence.reading") : t("receipt.evidence.all")}
      </Button>
      {unread}
      <EvidenceViewer
        projectId={projectId}
        shiftId={shift.id}
        entries={entries}
        openIndex={pending ? null : openIndex}
        onOpen={(index) => {
          setOpenIndex(index);
          if (index === null) setAsked(true);
        }}
      />
    </>
  );
};

/** The tokens a receipt recorded, as one count; none when usage was not recorded. */
const tokensOf = (tokens: TokenCount | undefined): number | undefined =>
  tokens === undefined ? undefined : tokens.input + tokens.cacheWrite + tokens.cacheRead + tokens.output + tokens.reasoning;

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

/** One receipt as a card: its item, its state, who worked it, when, how long, and its usage. */
const ReceiptCard = ({ projectId, shift, receipt }: Readonly<{ projectId: string; shift: ShiftDetail; receipt: ReceiptLink }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const labelOf = useReceiptLabel();
  const item = shift.items.find((one) => one.id === receipt.itemId);
  const working = atWork(shift, receipt);
  const missing = t("notRecorded");
  const figures = useFigures(shift);
  const said = [...new Set([figures.time(receipt), figures.usage(receipt)])].filter((words) => words !== "").join(" · ");
  return (
    <Stack gap={6} data-testid="receipt-row" {...{ [GUIDE_TARGET_ATTRIBUTE]: guideTarget(DESTINATION_KINDS.receipt, receipt.id) }}>
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle size="sm" fw={500} lineClamp={2}>
          <InlineText text={labelOf(shift, receipt)} />
        </CardTitle>
        {item !== undefined && <ItemStanding projectId={projectId} item={item} draft={undefined} working={working} />}
      </Group>
      <Text size="xs" c="dimmed">{receipt.agent ?? missing}</Text>
      <Text size="xs" c="dimmed">
        {receipt.startedAt === undefined ? missing : t("receiptCard.started", { when: format.dateTime(receipt.startedAt) })}
        {!unfinished(shift, receipt) && ` · ${receipt.endedAt === undefined ? missing : t("receiptCard.ended", { when: format.dateTime(receipt.endedAt) })}`}
      </Text>
      {said !== "" && <Text size="xs" c="dimmed">{said}</Text>}
    </Stack>
  );
};

/** A receipt of the list as a card. */
const receiptCard = (projectId: string, shift: ShiftDetail) => (receipt: ReceiptLink): ReactNode => <ReceiptCard projectId={projectId} shift={shift} receipt={receipt} />;

/** The shift's receipts in reading order, each opening in full view, beside the evidence kept for them; a shift with no evidence gives them the whole width. */
export const ReceiptList = ({ shift, projectId, work, cast, pace, layout, onOpen }: Readonly<{ shift: ShiftDetail; projectId: string; work: AtWork; cast: Cast; pace: ShiftPace; layout: ListView; onOpen: (receiptId: string) => void }>) => {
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
  const missing = t("notRecorded");
  const figures = useFigures(shift);
  const stateOf = (receipt: ReceiptLink): string => {
    const item = shift.items.find((one) => one.id === receipt.itemId);
    if (item === undefined) return receipt.kind === RECEIPT_KINDS.morning ? t("receipt.morning") : t("receiptCard.page");
    if (item.closing !== null) return t(`closings.${item.closing}`);
    return atWork(shift, receipt) ? t("item.working") : t(`item.${item.state}`);
  };
  const columns = useMemo<ColumnInput<ReceiptLink>[]>(
    () => [
      { key: "item", header: t("listColumns.item"), sortable: true, sortValue: (receipt) => rows.indexOf(receipt), accessor: wordsCell((receipt: ReceiptLink) => labelOf(shift, receipt), 220) },
      { key: "state", header: t("listColumns.state"), sortable: true, sortValue: stateOf, accessor: lineCell(stateOf) },
      { key: "agent", header: t("listColumns.agent"), sortable: true, sortValue: (receipt) => receipt.agent ?? null, accessor: lineCell((receipt: ReceiptLink) => receipt.agent ?? missing) },
      { key: "started", header: t("listColumns.started"), sortable: true, sortValue: (receipt) => receipt.startedAt ?? null, accessor: lineCell((receipt: ReceiptLink) => (receipt.startedAt === undefined ? missing : format.dateTime(receipt.startedAt))) },
      {
        key: "ended",
        header: t("listColumns.ended"),
        sortable: true,
        sortValue: (receipt) => (unfinished(shift, receipt) ? null : (receipt.endedAt ?? null)),
        accessor: lineCell((receipt: ReceiptLink) => {
          if (unfinished(shift, receipt)) return "";
          return receipt.endedAt === undefined ? missing : format.dateTime(receipt.endedAt);
        }),
      },
      {
        key: "time",
        header: t("listColumns.time"),
        sortable: true,
        sortValue: (receipt) => receipt.workingSeconds ?? null,
        accessor: lineCell(figures.time),
      },
      {
        key: "usage",
        header: t("listColumns.usage"),
        sortable: true,
        sortValue: (receipt) => tokensOf(receipt.tokens) ?? null,
        accessor: lineCell(figures.usage),
      },
    ],
    [format, labelOf, missing, rows, shift, t, figures],
  );
  const link = (receipt: ReceiptLink) => (
    <Button variant="subtle" size="xs" justify="flex-start" styles={WHOLE_TITLE} onClick={() => { onOpen(receipt.id); }}>
      <InlineText text={labelOf(shift, receipt)} />
    </Button>
  );
  return (
    <SimpleGrid cols={{ base: 1, md: shift.evidence.length === 0 ? 1 : 2 }} spacing="md">
      <Section title={t("sections.receipts")}>
        {shift.evidence.length > 0 && <AllEvidence projectId={projectId} shift={shift} />}
        {shift.receipts.length === 0 && <Text c="dimmed">{t("none")}</Text>}
        {shift.receipts.length > 0 && (
          <CatalogTable<ReceiptLink>
            tableId={`shift-receipts-${shift.id}`}
            label={t("sections.receipts")}
            rows={rows}
            rowKey={(receipt) => receipt.id}
            onRowClick={(receipt) => { onOpen(receipt.id); }}
            columns={columns}
            card={receiptCard(projectId, shift)}
            toolsIn="list"
            layout={layout}
          />
        )}
      </Section>
      {shift.evidence.length > 0 && (
        <Section title={t("sections.evidence")}>
          <Stack gap="sm">
            {evidenceGroups(shift).map((group) => (
              <Stack key={group.folder} gap={2} data-testid="evidence-group">
                {group.receipt === null ? <PathText path={group.folder} size="xs" fw={600} /> : link(group.receipt)}
                {group.files.map((file) => (
                  <PathText key={file.id} {...{ [GUIDE_TARGET_ATTRIBUTE]: guideTarget(DESTINATION_KINDS.evidence, file.id) }} path={file.path.slice(group.folder.length + 1)} size="xs" c="dimmed" ps="sm" />
                ))}
              </Stack>
            ))}
          </Stack>
        </Section>
      )}
    </SimpleGrid>
  );
};

/** One file of the shift's receipts folder, read and laid out for what it is. */
const ReceiptRecord = ({ projectId, shift, receiptId, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; receiptId: string; onOpen: (receiptId: string) => void }>) => {
  const receipt = useReceipt(projectId, shift.id, receiptId);
  const data = receipt.data;
  const folder = data === undefined ? "" : data.path.slice(0, Math.max(data.path.lastIndexOf("/"), 0));
  const pageContext = useMemo<BlockContext>(
    () => ({
      softBreaks: true,
      link: (href) => {
        const path = href.replace(/^\.\//, "");
        if (!MARKDOWN_FILE.test(path)) return null;
        const sibling = path.replace(MARKDOWN_FILE, "");
        if (shift.receipts.some((entry) => entry.id === sibling)) return { onClick: () => { onOpen(sibling); } };
        const named = linkedPath(`${folder}/`, path);
        return named === null ? null : { href: recordFileUrl(projectId, named) };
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

/** The shift's receipts, one open at a time, filling the screen, in reading order. */
export const ReceiptReader = ({ projectId, shift, receiptId, onOpen }: Readonly<{ projectId: string; shift: ShiftDetail; receiptId: string | null; onOpen: (receiptId: string | null) => void }>) => {
  const labelOf = useReceiptLabel();
  const entries = useMemo<readonly RecordEntry[]>(
    () =>
      receiptOrder(shift).map((receipt) => ({
        key: receipt.id,
        title: labelOf(shift, receipt),
        filePath: receipt.path,
        render: () => <ReceiptRecord projectId={projectId} shift={shift} receiptId={receipt.id} onOpen={onOpen} />,
      })),
    [shift, projectId, onOpen, labelOf],
  );
  return <RecordReader projectId={projectId} entries={entries} openKey={receiptId} onOpen={onOpen} />;
};

/** The shift's logs a reader opens: its snag log and its shift log. */
export const LOG_RECORDS = { snags: "snags", shiftLog: "shift-log" } as const;
export type LogRecord = (typeof LOG_RECORDS)[keyof typeof LOG_RECORDS];

/** One finding as a card: what was found, the evidence, how it was settled or that it is open, and its date. A long night logs hundreds, and only one that changed is read and drawn again. */
const SnagCard = memo(function SnagCard({ entry, links }: Readonly<{ entry: SnagEntry; links: BlockContext }>) {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { title, evidence, disposition, day } = entry;
  return (
    <Stack gap="xs" data-testid="snag-card">
      <CardTitle fw={600} lineClamp={4} opens={false}>
        <InlineText text={title} />
      </CardTitle>
      {evidence !== "" && <Blocks blocks={parseBlocks(evidence)} context={links} />}
      <Text size="xs" c="dimmed">{disposition ?? t("findingCard.open")}</Text>
      {day !== "" && <Text size="xs" c="dimmed">{t("findingCard.found", { when: format.calendarDate(day) })}</Text>}
    </Stack>
  );
});

/** A finding of the list as a card. */
const snagCard = (links: BlockContext) => (entry: SnagEntry): ReactNode => <SnagCard entry={entry} links={links} />;

/** A finding's evidence in the table. */
const evidenceCell = (links: BlockContext) => ({ evidence }: SnagEntry): ReactNode =>
  evidence === "" ? "" : (
    <Box miw={320}>
      <Blocks blocks={parseBlocks(evidence)} context={links} />
    </Box>
  );

/** The snags a shift logged, as cards or as a table. */
export const Snags = ({ projectId, shift, layout }: Readonly<{ projectId: string; shift: ShiftDetail; layout?: ListView }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const entries = shift.snags?.entries ?? [];
  const path = shift.snags?.path ?? null;
  const links = useMemo(() => recordLinks(projectId, path), [projectId, path]);
  const columns = useMemo<ColumnInput<SnagEntry>[]>(
    () => [
      { key: "finding", header: t("listColumns.finding"), sortable: true, sortValue: (entry) => entry.title, accessor: wordsCell((entry: SnagEntry) => entry.title, 220) },
      { key: "evidence", header: t("listColumns.evidence"), sortable: true, sortValue: (entry) => entry.evidence || null, accessor: evidenceCell(links) },
      { key: "settled", header: t("listColumns.settled"), sortable: true, sortValue: (entry) => entry.disposition ?? null, accessor: wordsCell((entry: SnagEntry) => entry.disposition ?? t("findingCard.open"), 160) },
      { key: "day", header: t("listColumns.day"), sortable: true, sortValue: (entry) => entry.day || null, accessor: lineCell((entry: SnagEntry) => (entry.day === "" ? "" : format.calendarDate(entry.day))) },
    ],
    [format, links, t],
  );
  // Two entries can read the same, so a row's key is not its text alone.
  const keys = useMemo(() => new Map(withKeys(entries, (entry) => entry.text).map(({ key, item }) => [item, key])), [entries]);
  if (entries.length === 0) return <Text c="dimmed">{t("none")}</Text>;
  if (layout === undefined) {
    return (
      <Stack gap="xs" data-testid="shift-snags">
        {withKeys(entries, (entry) => entry.text).map(({ key, item: entry }) => (
          <Paper key={key} withBorder radius="md" p="sm">
            <SnagCard entry={entry} links={links} />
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
        card={snagCard(links)}
        toolsIn="list"
        layout={layout}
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
