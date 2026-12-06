import type { FiledShift } from "@contracts/history";
import { NAMESPACES } from "@core/constants";
import { Stack, Title } from "@mantine/core";
import { useFormat } from "@shared/format";
import { CatalogTable } from "@shared/table/CatalogTable";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useProjectHistory } from "./api";
import { UsageTable } from "./UsageTable";

/** One project's filed shifts and its usage by run, model and teammate. */
export const HistoryPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const history = useProjectHistory(projectId);
  const format = useFormat();
  const data = history.data;
  return (
    <QueryState isPending={history.isPending} error={history.error} onRetry={() => void history.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          <Stack gap={4}>
            <Title order={3} size="h4">
              {t("filed")}
            </Title>
            {data.entries.length === 0 ? (
              <StateView state={{ kind: "empty", message: t("empty") }} />
            ) : (
              <CatalogTable<FiledShift>
                tableId={`history-${projectId}`}
                label={t("filed")}
                rows={data.entries}
                rowKey={(entry) => entry.folder}
                columns={[
                  { key: "title", header: t("columns.title"), sortable: true },
                  { key: "outcome", header: t("columns.outcome"), accessor: (entry) => entry.outcome ?? "—" },
                  { key: "duration", header: t("columns.duration"), accessor: (entry) => format.span(entry.duration) },
                ]}
              />
            )}
          </Stack>
          <UsageTable tableId={`usage-runs-${projectId}`} title={t("byRun")} rows={data.usage.byRun.map((run) => ({ key: run.run, name: run.run, totals: run.totals }))} />
          <UsageTable tableId={`usage-models-${projectId}`} title={t("byModel")} rows={data.usage.byModel.map((model) => ({ key: `${model.host ?? ""}-${model.model}`, name: model.model, totals: model.totals }))} />
          <UsageTable
            tableId={`usage-teammates-${projectId}`}
            title={t("byTeammate")}
            rows={data.usage.byTeammate.map((teammate) => ({ key: teammate.teammate ?? "", name: teammate.teammate ?? t("unnamed"), totals: teammate.totals }))}
          />
        </Stack>
      )}
    </QueryState>
  );
};
