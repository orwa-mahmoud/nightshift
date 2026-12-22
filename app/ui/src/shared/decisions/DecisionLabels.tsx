import type { LabelsResponse } from "@contracts/drafts";
import { Stack, Text } from "@mantine/core";
import { useActionClick } from "../catalog/use-action-click";
import { LabelBadges } from "../labels/LabelBadges";
import { isListed, type ProjectDecision } from "./answer";

/** The action that ranks and tags a decision, for a click and an agent alike. */
export const LABEL_ACTION = "decision.label";

/** A decision's priority and tags; pressing the priority changes it where it stands, answered or not, once the decision has a file. */
export const DecisionLabels = ({ decision, labels }: Readonly<{ decision: ProjectDecision; labels: LabelsResponse }>) => {
  const { send, problem } = useActionClick(LABEL_ACTION);
  const setPriority = (priority: string) => { send({ projectId: decision.projectId, decisionId: decision.id, priority }); };
  return (
    <Stack gap={2}>
      <LabelBadges labels={labels} priority={decision.priority} tags={decision.tags} onPriority={isListed(decision) ? undefined : setPriority} />
      {problem !== null && (
        <Text size="xs" c="red" role="alert">
          {problem}
        </Text>
      )}
    </Stack>
  );
};
