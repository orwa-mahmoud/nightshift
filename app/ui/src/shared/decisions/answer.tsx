import type { Decision, DecisionResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { ACTION_KINDS, RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Drawer, Group, Select, Stack, Text, Textarea } from "@mantine/core";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ApiError, sendJson } from "../api/client";
import { fillPath } from "../api/paths";
import { reportError } from "../api/report-error";
import { clickCall, useAction, useCatalog } from "../catalog/context";
import { readableMarkdown } from "../ui/readable-markdown";
import { QueryState } from "../ui/QueryState";
import { StateView } from "../ui/StateView";
import { textArgument } from "@shared/catalog/catalog";
import { useReceiptProblem } from "../catalog/receipt-problem";
import { usePlans } from "../plans/use-plans";

export const ANSWERS = ["approve", "reject", "follow-up", "ignore"] as const;
type Answer = (typeof ANSWERS)[number];
/** The status of a decision still waiting for its answer. */
export const DECISION_OPEN = "open";

export interface ProjectDecision extends Decision {
  readonly projectId: string;
  readonly projectName: string;
}

export const decisionKey = (decision: ProjectDecision): string => `${decision.projectId}-${decision.id}`;

export const answerDecision = (projectId: string, decisionId: string, answer: Answer, note: string, plan: string) =>
  sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decision, { projectId, decisionId }), "POST", {
    answer,
    ...(note === "" ? {} : { note }),
    ...(answer === "follow-up" ? { plan } : {}),
  });

/** A parked decision's question and its answer, wherever it is opened. */
export const AnswerDrawer = ({ decision, onClose }: Readonly<{ decision: ProjectDecision | null; onClose: () => void }>) => (
  <Drawer opened={decision !== null} onClose={onClose} position="right" size="lg" title={decision?.title}>
    {decision !== null && <AnswerForm key={decisionKey(decision)} decision={decision} onAnswered={onClose} />}
  </Drawer>
);

const AnswerForm = ({ decision, onAnswered }: Readonly<{ decision: ProjectDecision; onAnswered: () => void }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const [answer, setAnswer] = useState<Answer>("approve");
  const [note, setNote] = useState("");
  const [plan, setPlan] = useState<string | null>(null);
  const followUp = answer === "follow-up";
  const plans = usePlans(decision.projectId, followUp);
  const planNames = (plans.data?.plans ?? []).map((candidate) => candidate.name);
  const selectedPlan = plan !== null && planNames.includes(plan) ? plan : null;
  const canSubmit = !followUp || (selectedPlan !== null && plans.error === null);
  const submission = useMutation({
    mutationFn: () => catalog.execute(clickCall("decision.answer", { projectId: decision.projectId, decisionId: decision.id, answer, note, plan: selectedPlan ?? "" })),
    onError: (error) => { reportError(error, "decision.answer"); },
  });
  const error = submission.error !== null
    ? tCommon(`errors.${submission.error instanceof ApiError ? submission.error.code : "internal"}`)
    : submission.data !== undefined && submission.data.status !== RECEIPT_STATUSES.executed
      ? problemOf(submission.data)
      : null;

  const send = () => {
    submission.mutate(undefined, { onSuccess: (receipt) => {
      if (receipt.status === RECEIPT_STATUSES.executed) onAnswered();
    } });
  };
  return (
    <Stack gap="sm">
      <Text size="sm" c="dimmed">
        {decision.projectName} · {decision.run} · {decision.item}
      </Text>
      <Text size="sm" style={{ whiteSpace: "pre-wrap" }} data-testid="decision-text">
        {readableMarkdown(decision.text)}
      </Text>
      <Select label={t("answer.label")} data={ANSWERS.map((value) => ({ value, label: t(`answer.${value}`) }))} value={answer} onChange={(value) => { setAnswer(value ?? "approve"); }} allowDeselect={false} />
      {followUp && <FollowUpPlans plans={plans} choices={planNames} value={selectedPlan} onChange={setPlan} />}
      <Textarea label={t("answer.note")} value={note} onChange={(event) => { setNote(event.currentTarget.value); }} autosize minRows={2} />
      <Group justify="flex-end">
        <Button onClick={send} disabled={!canSubmit} loading={submission.isPending}>
          {t("answer.send")}
        </Button>
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

const FollowUpPlans = ({ plans, choices, value, onChange }: Readonly<{
  plans: ReturnType<typeof usePlans>;
  choices: string[];
  value: string | null;
  onChange: (value: string | null) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  return (
    <QueryState isPending={plans.isPending} error={plans.error} hasData={plans.data !== undefined} onRetry={() => void plans.refetch()}>
      {choices.length === 0
        ? <StateView state={{ kind: "empty", message: tPlans("empty") }} />
        : <Select label={t("answer.plan")} data={choices} value={value} onChange={onChange} searchable />}
    </QueryState>
  );
};

/** Lets the screen, and an agent through the catalog, answer the given decisions. */
export const useDecisionAnswer = (decisions: readonly ProjectDecision[]): void => {
  const queryClient = useQueryClient();
  const ids = decisions.map((decision) => decision.id);
  useAction(
    () => ({
      descriptor: {
        key: "decision.answer",
        kind: ACTION_KINDS.write,
        description: "Answer a parked decision: approve its default, reject it, add a follow-up to a plan, or ignore it.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: { type: "string", description: "The project's id." },
            decisionId: { type: "string", enum: ids.length === 0 ? [""] : ids, description: "The decision." },
            answer: { type: "string", enum: [...ANSWERS], description: "The answer." },
            note: { type: "string", description: "A note kept with the answer." },
            plan: { type: "string", description: "For a follow-up, the plan it joins." },
          },
          required: ["projectId", "decisionId", "answer"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: async (args) => {
        const projectId = String(args.projectId);
        const answer = args.answer as Answer;
        const result = await answerDecision(projectId, String(args.decisionId), answer, textArgument(args.note), textArgument(args.plan));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.decisions(projectId) });
        if (answer === "follow-up") void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.plans(projectId) });
        return result;
      },
    }),
    [ids.join("|")],
  );

};
