import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { useUsage } from "./api";
import { UsageTable } from "./UsageTable";

/** Usage across every project: by project, by model and by teammate. */
export const HistoryPage = () => {
  const { t } = useTranslation(NAMESPACES.history);
  const usage = useUsage();
  const data = usage.data;
  return (
    <QueryState isPending={usage.isPending} error={usage.error} onRetry={() => void usage.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          <UsageTable tableId="usage-projects" title={t("byProject")} rows={data.byProject.map((project) => ({ key: project.projectId, name: project.name, totals: project.totals }))} />
          <UsageTable tableId="usage-models" title={t("byModel")} rows={data.byModel.map((model) => ({ key: `${model.host ?? ""}-${model.model}`, name: model.model, totals: model.totals }))} />
          <UsageTable
            tableId="usage-teammates"
            title={t("byTeammate")}
            rows={data.byTeammate.map((teammate) => ({ key: teammate.teammate ?? "", name: teammate.teammate ?? t("unnamed"), totals: teammate.totals }))}
          />
        </Stack>
      )}
    </QueryState>
  );
};
