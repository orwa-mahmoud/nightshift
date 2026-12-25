import { NAMESPACES } from "@core/constants";
import { Anchor, Stack } from "@mantine/core";
import { projectTabPath } from "@shared/project-tabs";
import { useProjectHistory } from "@shared/records/api";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { CondensedSubjects } from "./CondensedSubjects";
import { DeleteOriginals } from "./DeleteOriginals";
import { DeliverySummaries } from "./DeliverySummaries";

/**
 * One project's history: what each condensed shift delivered and the decisions still in force.
 * The filed shifts themselves are in the Archive. With nothing summarized yet, it names the Archive action that writes a summary.
 */
export const HistoryPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.history);
  const { t: tCommon } = useTranslation();
  const history = useProjectHistory(projectId);
  const data = history.data;
  const nothingCondensed = data !== undefined && data.summaries.length === 0 && data.condensed === null && data.subjects.length === 0;
  return (
    <QueryState isPending={history.isPending} error={history.error} hasData={data !== undefined} onRetry={() => void history.refetch()}>
      {data !== undefined && (
        <Stack gap="lg">
          {nothingCondensed && (
            <Stack gap="xs" align="center">
              <StateView
                state={{
                  kind: "empty",
                  message: t("nothingCondensed", { archive: tCommon("project.tabs.archive"), more: tCommon("moreActions"), summarize: t("cleanup.title") }),
                }}
              />
              <Anchor component={Link} to={projectTabPath(projectId, "archive")} size="sm">
                {t("openArchive")}
              </Anchor>
            </Stack>
          )}
          <DeleteOriginals projectId={projectId} summaries={data.summaries} />
          <DeliverySummaries projectId={projectId} summaries={data.summaries} />
          <CondensedSubjects projectId={projectId} history={data} />
        </Stack>
      )}
    </QueryState>
  );
};
