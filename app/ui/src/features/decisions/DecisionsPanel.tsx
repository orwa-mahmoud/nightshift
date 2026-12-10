import { QueryState } from "@shared/ui/QueryState";
import { DecisionsList, useProjectDecisions } from "./DecisionsList";

/** One project's open decisions and notices. */
export const DecisionsPanel = ({ projectId }: Readonly<{ projectId: string }>) => {
  const decisions = useProjectDecisions(projectId);
  return (
    <QueryState isPending={decisions.isPending} error={decisions.error} hasData={decisions.hasData} onRetry={decisions.refetch}>
      <DecisionsList tableId={`decisions-${projectId}`} decisions={decisions.decisions} showProject={false} />
    </QueryState>
  );
};
