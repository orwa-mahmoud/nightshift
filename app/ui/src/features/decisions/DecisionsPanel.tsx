import { DecisionsList } from "./DecisionsList";

/** One project's decisions and notices. */
export const DecisionsPanel = ({ projectId }: Readonly<{ projectId: string }>) => (
  <DecisionsList tableId={`decisions-${projectId}`} projectId={projectId} showProject={false} />
);
