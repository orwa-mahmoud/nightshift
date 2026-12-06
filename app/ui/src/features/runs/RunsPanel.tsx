import type { RunState, RunSummary } from "@contracts/runs";
import { RUN_ROLES, RUN_STATES } from "@contracts/runs";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Badge } from "@mantine/core";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { useFormat } from "@shared/format";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { CatalogTable } from "@shared/table/CatalogTable";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useRuns } from "./api";
import { RUNS_PAGE_PATHS } from "./paths";
import { withHelpers } from "./run-insights";

export const RUN_STATE_COLORS: Readonly<Record<RunState, string>> = {
  [RUN_STATES.armed]: "teal",
  [RUN_STATES.stopped]: "orange",
  [RUN_STATES.ended]: "gray",
  [RUN_STATES.notArmed]: "gray",
};

const tokensOf = (run: RunSummary): number => run.tokens.input + run.tokens.output;

/** The runs table's columns. */
const runsColumnsOf = (t: TFunction<typeof NAMESPACES.runs>, format: ReturnType<typeof useFormat>): ColumnInput<RunSummary>[] => [
  { key: "title", header: t("columns.title"), sortable: true },
  {
    key: "state",
    header: t("columns.state"),
    sortable: true,
    accessor: (run) => (
      <Badge variant="light" color={RUN_STATE_COLORS[run.state]}>
        {t(`state.${run.state}`)}
      </Badge>
    ),
  },
  { key: "ticked", header: t("columns.items"), accessor: (run) => t("itemCount", { ticked: run.ticked, total: run.open + run.ticked + run.stopped }) },
  { key: "working", header: t("columns.working"), accessor: (run) => format.duration(run.time.workingSeconds) },
  { key: "tokens", header: t("columns.tokens"), accessor: (run) => format.number(tokensOf(run)) },
  { key: "models", header: t("columns.models"), accessor: (run) => run.models.map((model) => model.model).join(", ") || "—" },
];

/** A project's runs, live and filed, with each run's state, progress, time and tokens. */
export const RunsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.runs);
  const runs = useRuns(projectId);
  const format = useFormat();
  const runsColumns = useMemo(() => runsColumnsOf(t, format), [t, format]);
  const navigate = useNavigate();
  const all = runs.data?.runs ?? [];
  /** A helper or reviewer works one item of a shift, and shows on that shift's page, not as a run of its own. */
  const shifts = all.filter((run) => run.role === RUN_ROLES.shift).map((shift) => withHelpers(shift, all));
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
            projectId: { type: "string", description: "The project's id." },
            runId: { type: "string", enum: ids.length === 0 ? [""] : ids, description: "The run to open." },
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
    <QueryState isPending={runs.isPending} error={runs.error} onRetry={() => void runs.refetch()}>
      {shifts.length === 0 ? (
        <StateView state={{ kind: "empty", message: t("empty") }} />
      ) : (
        <CatalogTable<RunSummary>
          tableId={`runs-${projectId}`}
          label={t("table")}
          rows={shifts}
          rowKey={(run) => run.id}
          onRowClick={(run) => void navigate(fillPath(RUNS_PAGE_PATHS.run, { projectId, runId: run.id }))}
          columns={runsColumns}
        />
      )}
    </QueryState>
  );
};
