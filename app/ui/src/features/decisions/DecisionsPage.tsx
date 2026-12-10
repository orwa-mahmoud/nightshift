import { NAMESPACES } from "@core/constants";
import { Stack } from "@mantine/core";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { DecisionsList, useProjectDecisions } from "./DecisionsList";

/** Every open decision across every ready project, in one list. */
export const DecisionsPage = () => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const decisions = useProjectDecisions();
  return (
    <Stack gap="lg">
      <PageHeading name={t("table")} />
      <QueryState isPending={decisions.isPending} error={decisions.error} hasData={decisions.hasData} onRetry={decisions.refetch}>
        <DecisionsList tableId="decisions-all" decisions={decisions.decisions} plans={[]} showProject />
      </QueryState>
    </Stack>
  );
};
