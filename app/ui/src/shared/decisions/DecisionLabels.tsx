import type { LabelsResponse } from "@contracts/drafts";
import { Stack, Text } from "@mantine/core";
import { useActionClick } from "../catalog/use-action-click";
import { LabelBadges } from "../labels/LabelBadges";
import type { ProjectDecision } from "./answer";

/** The action that ranks and tags a decision, for a click and an agent alike. */
export const LABEL_ACTION = "decision.label";

/** A decision's priority and tags; pressing the priority changes it where it stands, answered or not. */
export const DecisionLabels = ({ decision, labels }: Readonly<{ decision: ProjectDecision; labels: LabelsResponse }>) => {
  const { send, problem } = useActionClick(LABEL_ACTION);
  return (
    <Stack gap={2}>
      <LabelBadges labels={labels} priority={decision.priority} tags={decision.tags} onPriority={(priority) => { send({ projectId: decision.projectId, decisionId: decision.id, priority }); }} />
      {problem !== null && (
        <Text size="xs" c="red" role="alert">
          {problem}
        </Text>
      )}
    </Stack>
  );
};
