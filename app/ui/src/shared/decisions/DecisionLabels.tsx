import { ACTION_KINDS, NO_ARGUMENTS, RECEIPT_STATUSES } from "@contracts/catalog";
import type { LabelsResponse } from "@contracts/drafts";
import type { DecisionResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { sendJson } from "../api/client";
import { useFailureText } from "../api/failure";
import { fillPath } from "../api/paths";
import { reportError } from "../api/report-error";
import { enumOf, projectIdField, textArgument, textListArgument } from "../catalog/arguments";
import { clickCall, useAction, useCatalog } from "../catalog/context";
import { useReceiptProblem } from "../catalog/receipt-problem";
import { LabelBadges } from "../labels/LabelBadges";
import type { ProjectDecision } from "./answer";

const LABEL_ACTION = "decision.label";

/** A decision's priority and tags; pressing the priority changes it where it stands, answered or not. */
export const DecisionLabels = ({ decision, labels }: Readonly<{ decision: ProjectDecision; labels: LabelsResponse }>) => {
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const failureText = useFailureText();
  const sending = useMutation({
    mutationFn: (priority: string) => catalog.execute(clickCall(LABEL_ACTION, { projectId: decision.projectId, decisionId: decision.id, priority })),
    onError: (error) => { reportError(error, LABEL_ACTION); },
  });
  const refused = sending.data !== undefined && sending.data.status !== RECEIPT_STATUSES.executed ? problemOf(sending.data) : null;
  const problem = sending.error === null ? refused : failureText(sending.error);
  return (
    <Stack gap={2}>
      <LabelBadges labels={labels} priority={decision.priority} tags={decision.tags} onPriority={(key) => { sending.mutate(key); }} />
      {problem !== null && (
        <Text size="xs" c="red" role="alert">
          {problem}
        </Text>
      )}
    </Stack>
  );
};

/** Lets the screen, and an agent through the catalog, rank and tag the decisions the list shows. */
export const useDecisionLabel = (decisions: readonly ProjectDecision[], labels: LabelsResponse): void => {
  const queryClient = useQueryClient();
  const ids = decisions.map((decision) => decision.id);
  const priorities = labels.priorities.map((label) => label.key);
  useAction(
    () => ({
      descriptor: {
        key: LABEL_ACTION,
        kind: ACTION_KINDS.write,
        description: "Set a decision's priority or its tags, answered or not. It answers nothing.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            decisionId: { type: "string", enum: enumOf(ids), description: "The decision." },
            priority: { type: "string", enum: ["", ...priorities], description: "Its priority; empty takes it off. Left out, it stays." },
            tags: { type: "array", items: { type: "string", enum: enumOf(labels.tags.map((label) => label.key)) }, description: "All the tags it carries; left out, they stay." },
          },
          required: ["projectId", "decisionId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const projectId = String(args.projectId);
        const result = await sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decisionLabels, { projectId, decisionId: String(args.decisionId) }), "POST", {
          ...(args.priority === undefined ? {} : { priority: textArgument(args.priority) }),
          ...(args.tags === undefined ? {} : { tags: textListArgument(args.tags, "tags") }),
        });
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.decisions(projectId) });
        return result;
      },
    }),
    [ids.join("|"), priorities.join("|")],
  );
};
