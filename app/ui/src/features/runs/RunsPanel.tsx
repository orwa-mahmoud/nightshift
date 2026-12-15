import type { RunState, RunSummary } from "@contracts/runs";
import { RUN_ROLES, RUN_STATES } from "@contracts/runs";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge, Group, Progress, Stack, Text } from "@mantine/core";
import { modelColourOf, modelNameOf } from "@shared/models/models";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useCallback, useMemo } from "react";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useRuns } from "./api";
import { RUNS_PAGE_PATHS } from "./paths";
import { newestFirst, withHelpers } from "./run-insights";
import { InlineText } from "@shared/markdown/InlineText";
import { enumOf, projectIdField } from "@shared/catalog/arguments";

export const RUN_STATE_COLORS: Readonly<Record<RunState, string>> = {
  [RUN_STATES.armed]: "teal",
  [RUN_STATES.stopped]: "orange",
  [RUN_STATES.ended]: "gray",
  [RUN_STATES.notArmed]: "gray",
};

const PERCENT = 100;

const tokensOf = (run: RunSummary): number => run.tokens.input + run.tokens.output;

const itemsOf = (run: RunSummary): number => run.open + run.ticked + run.stopped;
const doneShare = (run: RunSummary): number => (itemsOf(run) === 0 ? 0 : run.ticked / itemsOf(run));

const RunProgress = ({ run }: Readonly<{ run: RunSummary }>) => <Progress value={doneShare(run) * PERCENT} color="teal" size="sm" radius="xl" />;

/** The day a run was filed, or that it is live or waits to be filed. */
const whenText = (t: TFunction<typeof NAMESPACES.runs>, format: ReturnType<typeof useFormat>, run: RunSummary): string => {
  if (run.filedOn !== null) return format.calendarDate(run.filedOn);
  return run.state === RUN_STATES.ended ? t("notFiled") : t("liveNow");
};

/** The models that worked a run, each by its name and in its colour. */
const RunModels = ({ run }: Readonly<{ run: RunSummary }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const names = [...new Map(run.models.map((model) => [modelNameOf(model.model) ?? "", model.model])).entries()];
  return (
    <Group gap={10}>
      {names.map(([name, model]) => (
        <Group key={name} gap={5} wrap="nowrap">
          <span style={{ width: 8, height: 8, borderRadius: "50%", background: modelColourOf(model) }} />
          <Text size="xs">{name === "" ? t("modelNotRecorded") : name}</Text>
        </Group>
      ))}
    </Group>
  );
};

/** The runs table's columns. */
const runsColumnsOf = (t: TFunction<typeof NAMESPACES.runs>, format: ReturnType<typeof useFormat>): ColumnInput<RunSummary>[] => [
  { key: "title", header: t("columns.title"), sortable: true, sortValue: (run) => run.title, accessor: (run) => <InlineText text={run.title} /> },
  {
    key: "state",
    header: t("columns.state"),
    sortable: true,
    filter: { type: "select", external: true, options: Object.values(RUN_STATES).map((state) => ({ value: state, label: t(`state.${state}`) })) },
    accessor: (run) => (
      <Badge variant="light" color={RUN_STATE_COLORS[run.state]}>
        {t(`state.${run.state}`)}
      </Badge>
    ),
  },
  {
    key: "ticked",
    header: t("columns.items"),
    sortable: true,
    sortValue: doneShare,
    accessor: (run) => (
      <Stack gap={4} miw={110}>
        <Text size="xs">{t("itemCount", { ticked: run.ticked, total: itemsOf(run) })}</Text>
        <RunProgress run={run} />
      </Stack>
    ),
  },
  { key: "when", header: t("columns.when"), sortable: true, sortValue: (run) => run.filedOn ?? "9999", accessor: (run) => whenText(t, format, run) },
  { key: "working", header: t("columns.working"), sortable: true, sortValue: (run) => run.time.workingSeconds, accessor: (run) => format.duration(run.time.workingSeconds) },
  { key: "tokens", header: t("columns.tokens"), sortable: true, sortValue: tokensOf, accessor: (run) => (tokensOf(run) === 0 ? "—" : format.compact(tokensOf(run))) },
  { key: "models", header: t("columns.models"), accessor: (run) => <RunModels run={run} /> },
];

/** One run's card: its name and state, its items done, its time and tokens, and the models that worked it. */
const RunCard = ({ run }: Readonly<{ run: RunSummary }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const format = useFormat();
  return (
    <Stack gap="xs" data-testid="run-card">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <CardTitle fw={600} lineClamp={2}>
          <InlineText text={run.title} />
        </CardTitle>
        <Badge variant="light" color={RUN_STATE_COLORS[run.state]} style={{ flex: "none" }}>
          {t(`state.${run.state}`)}
        </Badge>
      </Group>
      <RunProgress run={run} />
      <Group justify="space-between" c="dimmed" gap="xs">
        <Text size="xs">{t("itemCount", { ticked: run.ticked, total: itemsOf(run) })}</Text>
        <Text size="xs">{whenText(t, format, run)}</Text>
      </Group>
      <Text size="xs" c="dimmed">
        {/* A run that worked and counted no tokens kept no usage record; it did not work for free. */}
        {tokensOf(run) === 0 && run.time.workingSeconds > 0
          ? t("timeNoTokens", { time: format.duration(run.time.workingSeconds) })
          : t("timeAndTokens", { time: format.duration(run.time.workingSeconds), tokens: format.compact(tokensOf(run)) })}
      </Text>
      <RunModels run={run} />
    </Stack>
  );
};

/** A project's runs, live and filed, with each run's state, progress, time and tokens. */
export const RunsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const runs = useRuns(projectId);
  const navigate = useNavigate();
  const format = useFormat();
  const runsColumns = useMemo(() => runsColumnsOf(t, format), [t, format]);
  const openRun = useCallback((run: RunSummary) => void navigate(fillPath(RUNS_PAGE_PATHS.run, { projectId, runId: run.id })), [navigate, projectId]);
  const runCard = useCallback((run: RunSummary) => <RunCard run={run} />, []);
  const all = runs.data?.runs ?? [];
  /** A helper or reviewer works one item of a shift, and shows on that shift's page, not as a run of its own. */
  const shifts = newestFirst(all.filter((run) => run.role === RUN_ROLES.shift).map((shift) => withHelpers(shift, all)));
  const ids = all.map((run) => run.id);

  useAction(
    () => ({
      descriptor: {
        key: "run.open",
        kind: ACTION_KINDS.navigate,
        description: "Open one of the project's runs: its items, receipts, snags and shift log.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            runId: { type: "string", enum: enumOf(ids), description: "The run to open." },
          },
          required: ["projectId", "runId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => navigate(fillPath(RUNS_PAGE_PATHS.run, { projectId: String(args.projectId), runId: String(args.runId) })),
    }),
    [ids.join("|"), navigate],
  );

  return (
    <QueryState isPending={runs.isPending} error={runs.error} hasData={runs.data !== undefined} onRetry={() => void runs.refetch()}>
      {shifts.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("empty") }} />
      ) : (
        <CatalogTable<RunSummary>
          tableId={`runs-${projectId}`}
          label={t("table")}
          rows={shifts}
          rowKey={(run) => run.id}
          onRowClick={openRun}
          columns={runsColumns}
          card={runCard}
        />
      )}
    </QueryState>
  );
};
