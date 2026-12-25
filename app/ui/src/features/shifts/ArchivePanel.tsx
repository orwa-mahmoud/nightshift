import type { ColumnInput } from "@adapttable/mantine";
import type { FiledShift } from "@contracts/history";
import type { ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_PLACES } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Group, Stack, Text } from "@mantine/core";
import { fillPath } from "@shared/api/paths";
import { useFormat } from "@shared/format";
import { InlineText } from "@shared/markdown/InlineText";
import { projectTabPath } from "@shared/project-tabs";
import { useProjectHistory } from "@shared/records/api";
import { READER_SURFACES, type RecordEntry, RecordReader } from "@shared/records/RecordReader";
import { Fact } from "@shared/records/RecordPart";
import { HistoryEntryCards } from "@shared/records/SummaryCards";
import { CardTitle } from "@shared/table/CardTitle";
import { CatalogTable } from "@shared/table/CatalogTable";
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
import { DATE_COLUMNS, dateColumns, doneShare, itemsOf, ShiftCard, ShiftModels, ShiftProgress, StandingBadge } from "./shift-list";

const NO_SHIFTS: readonly ShiftSummary[] = [];
const NO_ENTRIES: readonly FiledShift[] = [];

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

/** What is left of a filed shift: all of its records, or its summary alone. */
const Details = ({ row }: Readonly<{ row: ArchiveRow }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (row.shift !== null) return <StandingBadge shift={row.shift} />;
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
  return day === null ? "—" : format.calendarDate(day);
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
  return shift === null ? "—" : format.duration(shift.time.workingSeconds);
};

/** The models a filed shift used; a dash when only its summary remains. */
const ArchiveModels = ({ shift }: Readonly<{ shift: ShiftSummary | null }>) => (shift === null ? "—" : <ShiftModels shift={shift} />);

/** The table's columns for filed shifts. */
const archiveColumns = (t: TFunction<typeof NAMESPACES.shifts>): ColumnInput<ArchiveRow>[] => [
  { key: "title", header: t("columns.title"), sortable: true, sortValue: (row) => row.title, accessor: (row) => <ArchiveTitle title={row.title} /> },
  { key: "day", header: t("columns.when"), sortable: true, sortValue: (row) => row.orderedOn ?? "", accessor: (row) => <ArchiveWhen day={row.archivedOn} /> },
  { key: "details", header: t("columns.state"), accessor: (row) => <Details row={row} /> },
  {
    key: "done",
    header: t("columns.items"),
    sortable: true,
    sortValue: (row) => (row.shift === null ? -1 : doneShare(row.shift)),
    accessor: ({ shift, entry }) => <ArchiveDone shift={shift} entry={entry} />,
  },
  ...dateColumns<ArchiveRow>(t, (row) => row.shift),
  { key: "working", header: t("columns.working"), sortable: true, sortValue: (row) => row.shift?.time.workingSeconds ?? -1, accessor: ({ shift }) => <ArchiveWorking shift={shift} /> },
  { key: "models", header: t("columns.models"), accessor: ({ shift }) => <ArchiveModels shift={shift} /> },
];

const ArchiveCard = ({ row }: Readonly<{ row: ArchiveRow }>) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  if (row.shift !== null) {
    return (
      <ShiftCard shift={row.shift}>
        <FiledDay day={row.archivedOn} />
        <EntryFacts entry={row.entry} />
      </ShiftCard>
    );
  }
  return (
    <Stack gap="xs" data-testid="archive-entry">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>
          <InlineText text={row.title} />
        </CardTitle>
        <Details row={row} />
      </Group>
      <FiledDay day={row.archivedOn} />
      <EntryFacts entry={row.entry} />
      {row.entry?.outcome === null || row.entry?.outcome === undefined ? (
        <Text size="sm" lineClamp={3}>
          {t("archive.recordsGone")}
        </Text>
      ) : null}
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
  const all = shifts.data?.shifts ?? NO_SHIFTS;
  const entries = history.data?.entries ?? NO_ENTRIES;
  const rows = useMemo(() => {
    const filed = all.filter((shift) => shift.role === AGENT_ROLES.coordinator && shift.place === SHIFT_PLACES.filed);
    return archiveRows(filed.map((shift) => withAgents(shift, all)), entries);
  }, [all, entries]);
  const [openEntry, setOpenEntry] = useState<string | null>(null);
  const open = useCallback(
    (row: ArchiveRow) => {
      if (row.shift === null) setOpenEntry(row.key);
      else void navigate(fillPath(SHIFTS_PAGE_PATHS.shift, { projectId, shiftId: row.shift.id }));
    },
    [navigate, projectId],
  );
  const columns = useMemo(() => archiveColumns(t), [t]);
  const card = useCallback((row: ArchiveRow) => <ArchiveCard row={row} />, []);
  const indexPath = history.data?.indexPath ?? null;
  const delivered = useMemo(() => new Set((history.data?.summaries ?? []).map((summary) => summary.folder)), [history.data]);
  const summaries = useMemo<readonly RecordEntry[]>(
    () => rows.flatMap(({ key, title, shift, entry }) => (shift !== null || entry === null ? [] : [{ key, title, filePath: indexPath, render: () => <SummaryLeft projectId={projectId} entry={entry} delivered={delivered.has(entry.folder)} /> }])),
    [projectId, rows, indexPath, delivered],
  );
  return (
    <QueryState
      isPending={shifts.isPending || history.isPending}
      error={shifts.error ?? history.error}
      hasData={shifts.data !== undefined && history.data !== undefined}
      onRetry={() => void Promise.all([shifts.refetch(), history.refetch()])}
    >
      {rows.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("archive.empty") }} />
      ) : (
        <CatalogTable<ArchiveRow> tableId={`archive-${projectId}`} label={t("archive.table")} rows={rows} rowKey={(row) => row.key} onRowClick={open} columns={columns} card={card} highestFirst={DATE_COLUMNS} />
      )}
      <RecordReader projectId={projectId} entries={summaries} openKey={openEntry} onOpen={setOpenEntry} surface={READER_SURFACES.dialog} />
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
