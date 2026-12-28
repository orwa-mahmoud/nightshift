import { useListColumns } from "@shared/table/list-columns";
import type { ColumnInput } from "@adapttable/mantine";
import type { ScheduleRun, ScheduleStart, ScheduleSummary } from "@contracts/schedules";
import { START_OUTCOMES } from "@contracts/schedules";
import { NAMESPACES } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { Alert, Anchor, Badge, Group, Stack, Text } from "@mantine/core";
import { useChatPanel } from "@shared/chat/panel";
import { useFormat } from "@shared/format";
import { projectShiftPath } from "@shared/project-tabs";
import { CardTitle } from "@shared/table/CardTitle";
import { CatalogTable } from "@shared/table/CatalogTable";
import { lineCell, momentCell } from "@shared/table/cells";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import type { TFunction } from "i18next";
import { useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { scheduleKeyOf, useScheduleRuns, useScheduleStarts } from "./api";

type SchedulesT = TFunction<typeof NAMESPACES.schedules>;
type Format = ReturnType<typeof useFormat>;

const OUTCOME_COLORS: Readonly<Record<string, string>> = {
  [START_OUTCOMES.done]: "teal",
  [START_OUTCOMES.stopped]: "orange",
  [START_OUTCOMES.skipped]: "gray",
  [START_OUTCOMES.missed]: "orange",
  [START_OUTCOMES.failed]: "red",
};

/** What stands for a run with no outcome yet among the ones to filter by. */
const UNFINISHED = "unfinished";

const tookSeconds = (run: ScheduleStart) => (run.ended === null ? null : Math.max(0, Math.round((Date.parse(run.ended) - Date.parse(run.started)) / SECOND_MS)));

const RunOutcome = ({ run }: Readonly<{ run: ScheduleStart }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  if (run.outcome === null) return <Badge variant="light">{t("starts.unfinished")}</Badge>;
  return (
    <Badge variant="light" color={OUTCOME_COLORS[run.outcome] ?? "gray"} data-testid="shift-outcome">
      {t(`outcome.${run.outcome}`)}
    </Badge>
  );
};

/** Where a run led: its shift in the project, or the conversation it held, which opens beside the page. */
const RunLink = ({ run, projectId, onLeave }: Readonly<{ run: ScheduleStart; projectId: string | null; onLeave: (() => void) | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const panel = useChatPanel();
  const { session } = run;
  if (run.shift !== null && projectId !== null) {
    return (
      <Anchor component={Link} to={projectShiftPath(projectId, run.shift)} size="sm" onClick={(event) => { event.stopPropagation(); }}>
        {t("starts.shift", { id: run.shift })}
      </Anchor>
    );
  }
  if (session === null) return "—";
  return (
    <Anchor
      component="button"
      type="button"
      size="sm"
      onClick={(event) => {
        event.stopPropagation();
        onLeave?.();
        panel.open({ sessionId: session });
      }}
    >
      {t("starts.session")}
    </Anchor>
  );
};

/** The columns every list of runs has. `onLeave` closes what covers the page before a run's conversation opens beside it. */
const runColumnsOf = <Run extends ScheduleStart>(t: SchedulesT, format: Format, projectOf: (run: Run) => string | null, onLeave?: () => void): ColumnInput<Run>[] => [
  { key: "started", header: t("starts.started"), sortable: true, accessor: momentCell((run) => format.dateTime(run.started)) },
  {
    key: "outcome",
    header: t("starts.outcome"),
    sortable: true,
    sortValue: (run) => t(run.outcome === null ? "starts.unfinished" : `outcome.${run.outcome}`),
    filter: { type: "select", external: true, options: [{ value: UNFINISHED, label: t("starts.unfinished") }, ...Object.values(START_OUTCOMES).map((outcome) => ({ value: outcome, label: t(`outcome.${outcome}`) }))], getValue: (run) => run.outcome ?? UNFINISHED },
    accessor: (run) => <RunOutcome run={run} />,
  },
  { key: "took", align: "end", header: t("starts.took"), sortable: true, sortValue: tookSeconds, accessor: lineCell((run) => format.duration(tookSeconds(run))) },
  { key: "tokens", align: "end", header: t("starts.tokens"), sortable: true, sortValue: (run) => run.tokens, accessor: (run) => format.number(run.tokens) },
  { key: "link", header: t("starts.link"), accessor: (run) => <RunLink run={run} projectId={projectOf(run)} onLeave={onLeave} /> },
];

/** The runs of one schedule, newest first. `onLeave` closes the dialog they are in. */
export const RunsOf = ({ schedule, onLeave }: Readonly<{ schedule: ScheduleSummary; onLeave: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  const runs = useScheduleStarts(schedule);
  const columns = useMemo(() => runColumnsOf<ScheduleStart>(t, format, () => schedule.projectId, onLeave), [t, format, schedule.projectId, onLeave]);
  return (
    <QueryState isPending={runs.isPending} error={runs.error} hasData={runs.data !== undefined} onRetry={() => void runs.refetch()}>
      {(runs.data?.starts.length ?? 0) === 0 ? (
        <Text size="sm" c="dimmed">
          {t("starts.none")}
        </Text>
      ) : (
        <CatalogTable<ScheduleStart>
          tableId={`schedule-starts-${scheduleKeyOf(schedule).replace("/", "-")}`}
          label={t("starts.title")}
          rows={[...(runs.data?.starts ?? [])].sort((left, right) => Date.parse(right.started) - Date.parse(left.started))}
          rowKey={(run) => run.id}
          columns={columns}
          toolsIn="list"
        />
      )}
    </QueryState>
  );
};

const runKeyOf = (run: ScheduleRun): string => `${scheduleKeyOf(run.schedule)}/${run.id}`;

const RunCard = ({ run, where }: Readonly<{ run: ScheduleRun; where: string }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="schedule-run">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>
          {run.schedule.name}
        </CardTitle>
        <RunOutcome run={run} />
      </Group>
      <Text size="sm" c="dimmed">{[format.dateTime(run.started), where].join(" · ")}</Text>
      <Group justify="space-between" wrap="nowrap">
        <Text size="xs" c="dimmed">{[t("starts.took"), format.duration(tookSeconds(run))].join(" ")}{run.tokens === null ? "" : ` · ${format.compact(run.tokens)} ${t("starts.tokens")}`}</Text>
        <RunLink run={run} projectId={run.schedule.projectId} onLeave={undefined} />
      </Group>
    </Stack>
  );
};

/** Every run of every schedule, newest first, to narrow to one schedule or one place it belongs to. A press opens the schedule it was. */
export const EveryRun = ({ whereOf, onOpen }: Readonly<{ whereOf: (schedule: ScheduleRun["schedule"]) => string; onOpen: (scheduleKey: string) => void }>) => {
  const { t } = useTranslation(NAMESPACES.schedules);
  const format = useFormat();
  const { name } = useListColumns();
  const read = useScheduleRuns();
  const runs = useMemo(() => read.data?.runs ?? [], [read.data]);
  const columns = useMemo<ColumnInput<ScheduleRun>[]>(() => {
    const schedules = new Map(runs.map(({ schedule }) => [scheduleKeyOf(schedule), schedule.name]));
    const places = [...new Set(runs.map(({ schedule }) => whereOf(schedule)))].sort((left, right) => left.localeCompare(right));
    return [
      { key: "name", header: name, sortable: true, sortValue: (run) => run.schedule.name, filter: { type: "select", external: true, options: [...schedules].map(([value, label]) => ({ value, label })), getValue: (run) => scheduleKeyOf(run.schedule) }, accessor: (run) => run.schedule.name },
      { key: "where", header: t("columns.where"), sortable: true, sortValue: (run) => whereOf(run.schedule), filter: { type: "select", external: true, options: places.map((place) => ({ value: place, label: place })), getValue: (run) => whereOf(run.schedule) }, accessor: (run) => whereOf(run.schedule) },
      ...runColumnsOf<ScheduleRun>(t, format, (run) => run.schedule.projectId),
    ];
  }, [t, format, name, runs, whereOf]);
  const card = useCallback((run: ScheduleRun) => <RunCard run={run} where={whereOf(run.schedule)} />, [whereOf]);
  const unread = read.data?.unread ?? [];
  return (
    <QueryState isPending={read.isPending} error={read.error} hasData={read.data !== undefined} onRetry={() => void read.refetch()}>
      {unread.length > 0 && <Alert color="orange" variant="light">{t("runs.unread", { names: format.names(unread) })}</Alert>}
      {runs.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("runs.empty") }} />
      ) : (
        <CatalogTable<ScheduleRun> tableId="schedule-runs" label={t("tabs.runs")} rows={runs} rowKey={runKeyOf} paged onRowClick={(run) => { onOpen(scheduleKeyOf(run.schedule)); }} columns={columns} card={card} />
      )}
    </QueryState>
  );
};
