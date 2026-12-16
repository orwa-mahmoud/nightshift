import type { Decision, DecisionResponse, DecisionState } from "@contracts/plans";
import { DECISION_STATES, PLAN_PATHS } from "@contracts/plans";
import { ACTION_KINDS, RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Autocomplete, Button, Group, SimpleGrid, Stack, Text, Textarea } from "@mantine/core";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { errorCodeOf, sendJson } from "../api/client";
import { fillPath } from "../api/paths";
import { reportError } from "../api/report-error";
import { clickCall, useAction, useCatalog } from "../catalog/context";
import { QueryState } from "../ui/QueryState";
import { StateView } from "../ui/StateView";
import { enumOf, projectIdField, textArgument } from "@shared/catalog/arguments";
import { useReceiptProblem } from "../catalog/receipt-problem";
import { usePlans } from "../plans/use-plans";

export const ANSWERS = ["approve", "reject", "later", "follow-up", "ignore"] as const;
export type Answer = (typeof ANSWERS)[number];
/** The colour each state is shown in, wherever a decision's state is a badge. */
export const STATE_COLOURS: Readonly<Record<DecisionState, string>> = {
  [DECISION_STATES.open]: "blue",
  [DECISION_STATES.answered]: "teal",
  [DECISION_STATES.approved]: "teal",
  [DECISION_STATES.rejected]: "red",
  [DECISION_STATES.followUp]: "grape",
  [DECISION_STATES.later]: "indigo",
  [DECISION_STATES.ignored]: "gray",
};

/** The colour each answer is shown in: the colour of the state it leaves the decision in. */
export const ANSWER_COLOURS: Readonly<Record<Answer, string>> = {
  approve: STATE_COLOURS[DECISION_STATES.approved],
  reject: STATE_COLOURS[DECISION_STATES.rejected],
  later: STATE_COLOURS[DECISION_STATES.later],
  "follow-up": STATE_COLOURS[DECISION_STATES.followUp],
  ignore: STATE_COLOURS[DECISION_STATES.ignored],
};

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

/**
 * The controls that answer an open decision: the answers, each saying what it does, the note
 * (for a rejection, the reason the shift reads), and the plan a follow-up joins or starts. `initial` is the
 * answer chosen when the form opens.
 */
export const AnswerForm = ({ decision, onAnswered, initial = "approve" }: Readonly<{ decision: ProjectDecision; onAnswered: () => void; initial?: Answer | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const [answer, setAnswer] = useState<Answer>(initial);
  const [note, setNote] = useState("");
  const [plan, setPlan] = useState("");
  const hints = useId();
  const followUp = answer === "follow-up";
  const plans = usePlans(decision.projectId, followUp);
  const planNames = (plans.data?.plans ?? []).map((candidate) => candidate.name);
  const chosenPlan = plan.trim();
  const canSubmit = !followUp || (chosenPlan !== "" && plans.error === null);
  const submission = useMutation({
    mutationFn: () => catalog.execute(clickCall("decision.answer", { projectId: decision.projectId, decisionId: decision.id, answer, note, plan: followUp ? chosenPlan : "" })),
    onError: (error) => { reportError(error, "decision.answer"); },
  });
  /** Why the answer did not go through: the request failed, or the catalog refused it. Null when it did, or is not sent yet. */
  const answerError = (): string | null => {
    if (submission.error !== null) return tCommon(`errors.${errorCodeOf(submission.error)}`);
    if (submission.data !== undefined && submission.data.status !== RECEIPT_STATUSES.executed) return problemOf(submission.data);
    return null;
  };
  const error = answerError();

  const send = () => {
    submission.mutate(undefined, { onSuccess: (receipt) => {
      if (receipt.status === RECEIPT_STATUSES.executed) onAnswered();
    } });
  };
  return (
    <Stack gap="sm" data-testid="decision-answer">
      <Stack gap={6}>
        {/* Each answer is its own button, so Tab and Shift+Tab step through them; the one chosen is pressed. */}
        <SimpleGrid cols={{ base: 1, xs: 2 }} spacing="xs" role="group" aria-label={t("answer.label")}>
          {ANSWERS.map((value) => (
            <Button
              key={value}
              size="sm"
              radius="md"
              color={ANSWER_COLOURS[value]}
              variant={value === answer ? "light" : "default"}
              h="100%"
              py={8}
              justify="flex-start"
              styles={{ label: { whiteSpace: "normal", textAlign: "start", lineHeight: 1.3 } }}
              aria-pressed={value === answer}
              aria-label={t(`answer.${value}`)}
              aria-describedby={`${hints}-${value}`}
              onClick={() => { setAnswer(value); }}
            >
              <span>
                {t(`answer.${value}`)}
                <Text id={`${hints}-${value}`} component="span" display="block" size="xs" fw={400} c={value === answer ? "inherit" : "dimmed"}>
                  {t(`answer.hints.${value}`)}
                </Text>
              </span>
            </Button>
          ))}
        </SimpleGrid>
      </Stack>
      {followUp && <FollowUpPlans plans={plans} choices={planNames} value={plan} onChange={setPlan} />}
      <Textarea
        label={answer === "reject" ? t("answer.why") : t("answer.note")}
        value={note}
        onChange={(event) => { setNote(event.currentTarget.value); }}
        autosize
        minRows={1}
        data-autofocus={answer === "reject" ? true : undefined}
      />
      <Group justify="flex-end">
        <Button color={ANSWER_COLOURS[answer]} onClick={send} disabled={!canSubmit} loading={submission.isPending}>
          {t(`answer.do.${answer}`)}
        </Button>
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};

const FollowUpPlans = ({ plans, choices, value, onChange }: Readonly<{
  plans: ReturnType<typeof usePlans>;
  choices: string[];
  value: string;
  onChange: (value: string) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const name = value.trim();
  return (
    <QueryState isPending={plans.isPending} error={plans.error} hasData={plans.data !== undefined} onRetry={() => void plans.refetch()}>
      <Autocomplete
        label={t("answer.plan")}
        placeholder={t("answer.planNew")}
        description={name !== "" && !choices.includes(name) ? t("answer.planStarts", { name }) : undefined}
        inputWrapperOrder={["label", "input", "description"]}
        data={choices}
        value={value}
        onChange={onChange}
      />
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
        description: "Answer a parked decision: approve its default, reject it, put it off into a draft (later) with its default in force, add a follow-up to a plan, or ignore it.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            decisionId: { type: "string", enum: enumOf(ids), description: "The decision." },
            answer: { type: "string", enum: [...ANSWERS], description: "The answer." },
            note: { type: "string", description: "A note kept with the answer." },
            plan: { type: "string", description: "For a follow-up, the plan it joins, or the name of a new one." },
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
