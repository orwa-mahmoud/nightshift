import { PROJECT_STATES } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { PageTitle } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { DecisionsList, useProjectDecisions } from "./DecisionsList";
import { useProjects } from "@shared/projects/use-projects";

/** Every open decision across every ready project, in one list. */
export const DecisionsPage = () => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const projects = useProjects();
  const ready = (projects.data?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);
  const decisions = useProjectDecisions(ready);
  return (
    <Stack gap="lg">
      <PageTitle name={t("table")} subtitle={t("subtitle")} />
      <QueryState isPending={projects.isPending || decisions.isPending} error={projects.error ?? decisions.error} onRetry={decisions.refetch}>
        <DecisionsList tableId="decisions-all" decisions={decisions.decisions} plans={[]} showProject />
      </QueryState>
    </Stack>
  );
};
