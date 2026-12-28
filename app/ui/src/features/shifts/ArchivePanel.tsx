import type { Freed } from "@contracts/health";
import { type ListColumns, useListColumns } from "@shared/table/list-columns";
import { IconArchive } from "@tabler/icons-react";
import type { ColumnInput } from "@adapttable/mantine";
import type { DeliverySummary, FiledShift } from "@contracts/history";
import type { ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_PLACES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Stack, Text } from "@mantine/core";
import { fillPath } from "@shared/api/paths";
import { useFormat } from "@shared/format";
import { DELETE_KINDS, DeleteFiled, type DeleteKind } from "@shared/history/DeleteFiled";
import { DeliverySummaryView } from "@shared/history/DeliverySummaries";
import { freedByFolder, useLogs, useOriginals } from "@shared/history/retention";
import { InlineText } from "@shared/markdown/InlineText";
import { projectTabPath } from "@shared/project-tabs";
import { useProjectHistory } from "@shared/records/api";
import { READER_SURFACES, type RecordEntry, RecordReader } from "@shared/records/RecordReader";
import { Fact } from "@shared/records/RecordPart";
import { HistoryEntryCards } from "@shared/records/SummaryCards";
import { CardTitle } from "@shared/table/CardTitle";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell } from "@shared/table/cells";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import type { TFunction } from "i18next";
import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";
import { useShifts } from "./api";
import { type ArchiveRow, archiveRows } from "./archive";
import { SHIFTS_PAGE_PATHS } from "./paths";
import { withAgents } from "./shift-insights";
import { standingKey } from "@shared/shifts/standing";
import { dateColumns, doneShare, itemsOf, modelsText, ShiftCard, ShiftModels, ShiftProgress, StandingBadge } from "./shift-list";

const NO_SHIFTS: readonly ShiftSummary[] = [];
const NO_ENTRIES: readonly FiledShift[] = [];
const NO_SUMMARIES: readonly DeliverySummary[] = [];

/** The archive folder a row belongs to. */
const folderOf = (row: ArchiveRow): string | null => row.shift?.archive ?? row.entry?.folder ?? null;

/** The day a shift was archived, or that it is not on record. */
const FiledDay = ({ day }: Readonly<{ day: string | null }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  return (
    <Text size="xs" c="dimmed">
      {day === null ? t("archive.noDay") : t("filed", { date: format.calendarDate(day) })}
    </Text>
  );
};

/** How a filed shift stands, or what is left of it, in the words of its badge. */
const detailsText = (t: TFunction<typeof NAMESPACES.shifts>, row: ArchiveRow, summary: DeliverySummary | null): string => {
  if (row.shift !== null) return t(standingKey(row.shift));
  return t(summary === null ? "archive.summaryOnly" : "archive.recordsDeleted");
};

/** What is left of a filed shift: all of its records, or its summary alone. */
const Details = ({ row, summary }: Readonly<{ row: ArchiveRow; summary: DeliverySummary | null }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (row.shift !== null) {
    return (
      <Group gap={8} wrap="nowrap" style={{ flex: "none" }}>
        {summary !== null && (
          <Badge variant="light" color={summary.missing.length === 0 ? "teal" : "orange"} tt="none" data-testid="summarized">
            {t("archive.summarized")}
          </Badge>
        )}
        <StandingBadge shift={row.shift} />
      </Group>
    );
  }
  if (summary !== null) {
    return (
      <Badge variant="default" tt="none" style={{ flex: "none" }} data-testid="records-deleted">
        {t("archive.recordsDeleted")}
      </Badge>
    );
  }
  return (
    <Badge variant="default" tt="none" style={{ flex: "none" }} data-testid="summary-only">
      {t("archive.summaryOnly")}
    </Badge>
  );
};

/** The title of a filed shift, as the table shows it. */
const ArchiveTitle = ({ title }: Readonly<{ title: string }>) => <InlineText text={title} />;

/** The goal and the outcome the history index kept of a filed shift, when it has them. */
const EntryFacts = ({ entry }: Readonly<{ entry: FiledShift | null }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  if (entry === null || (entry.objective === null && entry.outcome === null)) return null;
  return (
    <Stack gap={4}>
      {entry.objective !== null && (
        <Fact label={t("entry.fields.objective")}>
          <InlineText text={entry.objective} />
        </Fact>
      )}
      {entry.outcome !== null && (
        <Fact label={t("entry.fields.outcome")}>
          <InlineText text={entry.outcome} />
        </Fact>
      )}
    </Stack>
  );
};

/** The day a filed shift was archived; a dash when it is not on record. */
const ArchiveWhen = ({ day }: Readonly<{ day: string | null }>) => {
  const format = useFormat();
  return lineCell((on: string | null) => (on === null ? "—" : format.calendarDate(on)))(day);
};

/** How far a filed shift got: its items, or the outcome the history kept. */
const ArchiveDone = ({ shift, entry }: Readonly<{ shift: ShiftSummary | null; entry: FiledShift | null }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (shift === null) return entry?.outcome ?? "—";
  return (
    <Stack gap={4} miw={110}>
      <Text size="xs">{t("itemCount", { ticked: shift.ticked, total: itemsOf(shift) })}</Text>
      <ShiftProgress shift={shift} />
    </Stack>
  );
};

/** How long a filed shift worked; a dash when only its summary remains. */
const ArchiveWorking = ({ shift }: Readonly<{ shift: ShiftSummary | null }>) => {
  const format = useFormat();
  return lineCell((filed: ShiftSummary | null) => (filed === null ? "—" : format.duration(filed.time.workingSeconds)))(shift);
};

/** The models a filed shift used; a dash when only its summary remains. */
const ArchiveModels = ({ shift }: Readonly<{ shift: ShiftSummary | null }>) => (shift === null ? "—" : <ShiftModels shift={shift} />);

/** The day a shift was archived sorts with the newest first, as its other times do. */
const ARCHIVED_FIRST = ["day"];

/** The table's columns for filed shifts. */
const archiveColumns = (t: TFunction<typeof NAMESPACES.shifts>, shared: ListColumns, summaryOf: (row: ArchiveRow) => DeliverySummary | null): ColumnInput<ArchiveRow>[] => [
  { key: "title", header: shared.name, sortable: true, sortValue: (row) => row.title, accessor: (row) => <ArchiveTitle title={row.title} /> },
  { key: "day", header: t("columns.when"), sortable: true, sortValue: (row) => row.orderedOn ?? null, accessor: (row) => <ArchiveWhen day={row.archivedOn} /> },
  { key: "details", header: t("columns.state"), sortable: true, sortValue: (row) => detailsText(t, row, summaryOf(row)), accessor: (row) => <Details row={row} summary={summaryOf(row)} /> },
  {
    key: "done",
    header: t("columns.items"),
    sortable: true,
    sortValue: (row) => (row.shift === null ? null : doneShare(row.shift)),
    accessor: ({ shift, entry }) => <ArchiveDone shift={shift} entry={entry} />,
  },
  ...dateColumns<ArchiveRow>(shared, (row) => row.shift),
  { key: "working", align: "end", header: t("columns.working"), sortable: true, sortValue: (row) => row.shift?.time.workingSeconds ?? null, accessor: ({ shift }) => <ArchiveWorking shift={shift} /> },
  { key: "models", header: t("columns.models"), sortable: true, sortValue: ({ shift }) => (shift === null ? null : modelsText(shift)), accessor: ({ shift }) => <ArchiveModels shift={shift} /> },
];

interface CardLook {
  readonly summary: DeliverySummary | null;
  readonly recordsFreed: Freed | null;
  readonly logsFreed: Freed | null;
  readonly recordsReady: boolean;
  readonly logsReady: boolean;
  readonly onOpenSummary: (folder: string) => void;
  readonly onDelete: (folder: string, kind: DeleteKind) => void;
}

/** What a summarized card says, and what can be deleted of it. */
const CardActions = ({ folder, look }: Readonly<{ folder: string; look: CardLook }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const format = useFormat();
  const { summary, recordsFreed, logsFreed, recordsReady, logsReady } = look;
  const whole = summary !== null && summary.missing.length === 0 && summary.records !== null;
  const missing = summary !== null && summary.missing.length > 0;
  return (
    <Stack gap="xs" onClick={(event) => { event.stopPropagation(); }}>
      {(summary?.records ?? null) !== null && (
        <Group gap="xs">
          <Badge
            component="button"
            type="button"
            variant="light"
            color={whole ? "teal" : "orange"}
            tt="none"
            style={{ cursor: "pointer" }}
            data-testid="summarized"
            onClick={() => { look.onOpenSummary(folder); }}
          >
            {t("archive.summarized")}
          </Badge>
        </Group>
      )}
      {missing && (
        <Stack gap={2} data-testid="summary-missing">
          <Text size="sm" c="orange">{t("archive.missing")}</Text>
          {summary.missing.map((item) => (
            <Text key={item} size="sm" c="dimmed"><InlineText text={item} /></Text>
          ))}
        </Stack>
      )}
      {whole && recordsReady && recordsFreed !== null && recordsFreed.most > 0 && (
        <Text size="sm" data-testid="records-tip">
          {t("archive.canDelete", { size: format.freed(recordsFreed) })}
        </Text>
      )}
      {logsReady && logsFreed !== null && logsFreed.most > 0 && (
        <Text size="sm" data-testid="logs-tip">
          {t("archive.logsFree", { size: format.freed(logsFreed) })}
        </Text>
      )}
      <Group gap="xs">
        {whole && recordsReady && (
          <Button size="xs" color="red" variant="light" onClick={() => { look.onDelete(folder, DELETE_KINDS.records); }}>
            {t("archive.deleteRecords")}
          </Button>
        )}
        {logsReady && logsFreed !== null && logsFreed.most > 0 && (
          <Button size="xs" variant="default" onClick={() => { look.onDelete(folder, DELETE_KINDS.logs); }}>
            {t("archive.deleteLogs")}
          </Button>
        )}
      </Group>
    </Stack>
  );
};

const ArchiveCard = ({ row, look }: Readonly<{ row: ArchiveRow; look: CardLook }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const folder = folderOf(row);
  const actions = folder === null ? null : <CardActions folder={folder} look={look} />;
  if (row.shift !== null) {
    return (
      <ShiftCard shift={row.shift} actions={actions}>
        <FiledDay day={row.archivedOn} />
        <EntryFacts entry={row.entry} />
      </ShiftCard>
    );
  }
  return (
    <Stack gap="xs" data-testid="archive-entry">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600}>
          <InlineText text={row.title} />
        </CardTitle>
        <Details row={row} summary={look.summary} />
      </Group>
      <FiledDay day={row.archivedOn} />
      <EntryFacts entry={row.entry} />
      {look.summary !== null && (
        <Text size="sm">
          {t("archive.recordsDeleted")}{" "}
          {folder !== null && (
            <Anchor
              component="button"
              type="button"
              size="sm"
              onClick={(event) => {
                event.stopPropagation();
                look.onOpenSummary(folder);
              }}
            >
              {t("archive.openSummary")}
            </Anchor>
          )}
        </Text>
      )}
      {look.summary === null && (row.entry?.outcome ?? null) === null && (
        <Text size="sm" lineClamp={3}>
          {t("archive.recordsGone")}
        </Text>
      )}
      {actions}
    </Stack>
  );
};

/**
 * Every filed shift of a project, the newest first. One whose records are there opens on the page a live
 * shift has; one only the history index still names opens as the summary it left there.
 */
export const ArchivePanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const navigate = useNavigate();
  const shifts = useShifts(projectId);
  const history = useProjectHistory(projectId);
  const originals = useOriginals(projectId, history.data !== undefined);
  const logs = useLogs(projectId, history.data !== undefined);
  const all = shifts.data?.shifts ?? NO_SHIFTS;
  const entries = history.data?.entries ?? NO_ENTRIES;
  const summaries = history.data?.summaries ?? NO_SUMMARIES;
  const rows = useMemo(() => {
    const filed = all.filter((shift) => shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.filed);
    return archiveRows(filed.map((shift) => withAgents(shift, all)), entries);
  }, [all, entries]);
  const summaryOf = useCallback(
    (row: ArchiveRow) => {
      const folder = folderOf(row);
      return folder === null ? null : (summaries.find((one) => one.folder === folder) ?? null);
    },
    [summaries],
  );
  const [openEntry, setOpenEntry] = useState<string | null>(null);
  const [openSummary, setOpenSummary] = useState<string | null>(null);
  const [deleting, setDeleting] = useState<{ folder: string; kind: DeleteKind } | null>(null);
  const open = useCallback(
    (row: ArchiveRow) => {
      if (row.shift === null) setOpenEntry(row.key);
      else void navigate(fillPath(SHIFTS_PAGE_PATHS.shift, { projectId, shiftId: row.shift.id }));
    },
    [navigate, projectId],
  );
  const shared = useListColumns();
  const columns = useMemo(() => archiveColumns(t, shared, summaryOf), [t, shared, summaryOf]);
  const lookOf = useCallback(
    (row: ArchiveRow): CardLook => {
      const folder = folderOf(row);
      const recordsReady = originals.data !== undefined;
      const logsReady = logs.data !== undefined;
      return {
        summary: summaryOf(row),
        recordsFreed: folder === null || originals.data === undefined ? null : freedByFolder(originals.data.candidates, folder),
        logsFreed: folder === null || logs.data === undefined ? null : freedByFolder(logs.data.candidates, folder),
        recordsReady,
        logsReady,
        onOpenSummary: setOpenSummary,
        onDelete: (one, kind) => { setDeleting({ folder: one, kind }); },
      };
    },
    [summaryOf, originals.data, logs.data],
  );
  const card = useCallback((row: ArchiveRow) => <ArchiveCard row={row} look={lookOf(row)} />, [lookOf]);
  const indexPath = history.data?.indexPath ?? null;
  const delivered = useMemo(() => new Set(summaries.map((summary) => summary.folder)), [summaries]);
  const gone = useMemo<readonly RecordEntry[]>(
    () => rows.flatMap(({ key, title, shift, entry }) => (shift !== null || entry === null ? [] : [{ key, title, filePath: indexPath, render: () => <SummaryLeft projectId={projectId} entry={entry} delivered={delivered.has(entry.folder)} /> }])),
    [projectId, rows, indexPath, delivered],
  );
  const opened = summaries.find((one) => one.folder === openSummary) ?? null;
  const deletingRow = deleting === null ? null : rows.find((row) => folderOf(row) === deleting.folder) ?? null;
  return (
    <QueryState
      isPending={shifts.isPending || history.isPending}
      error={shifts.error ?? history.error}
      hasData={shifts.data !== undefined && history.data !== undefined}
      onRetry={() => void Promise.all([shifts.refetch(), history.refetch()])}
    >
      {rows.length === 0 ? (
        <StateView state={{ kind: "empty", icon: IconArchive, title: t("archive.emptyTitle"), message: t("archive.empty") }} />
      ) : (
        <CatalogTable<ArchiveRow> tableId={`archive-${projectId}`} label={t("archive.table")} rows={rows} rowKey={(row) => row.key} onRowClick={open} columns={columns} card={card} highestFirst={ARCHIVED_FIRST} />
      )}
      <RecordReader projectId={projectId} entries={gone} openKey={openEntry} onOpen={setOpenEntry} surface={READER_SURFACES.dialog} />
      {opened !== null && (
        <RecordReader
          projectId={projectId}
          entries={[{ key: opened.folder, title: opened.title === "" ? opened.folder : opened.title, filePath: opened.path, render: () => <DeliverySummaryView projectId={projectId} summary={opened} /> }]}
          openKey={opened.folder}
          onOpen={(key) => { setOpenSummary(key); }}
          surface={READER_SURFACES.dialog}
        />
      )}
      {deleting !== null && deletingRow !== null && folderOf(deletingRow) !== null && (
        <DeleteFiled
          projectId={projectId}
          folder={deleting.folder}
          title={deletingRow.title}
          kind={deleting.kind}
          summary={summaryOf(deletingRow)}
          opened
          onClose={() => { setDeleting(null); }}
        />
      )}
    </QueryState>
  );
};

/** What the history index kept of a shift whose own records are gone. */
const SummaryLeft = ({ projectId, entry, delivered }: Readonly<{ projectId: string; entry: FiledShift; /** History keeps what each of its items delivered. */ delivered: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  return (
    <Stack gap="md">
      <Text size="sm" c="dimmed">
        {t("archive.recordsGone")}{" "}
        {delivered && (
          <Anchor component={Link} to={projectTabPath(projectId, "history")} size="sm">
            {t("archive.delivered")}
          </Anchor>
        )}
      </Text>
      <HistoryEntryCards entry={entry} />
    </Stack>
  );
};
