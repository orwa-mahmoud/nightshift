import type { Decision, DecisionResponse, DecisionState } from "@contracts/plans";
import { DECISION_STATES, PLAN_PATHS } from "@contracts/plans";
import { ANSWER_ACTION } from "@contracts/delegation";
import { RECEIPT_STATUSES } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Select, SimpleGrid, Stack, Text, Textarea } from "@mantine/core";
import { useMutation } from "@tanstack/react-query";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { errorCodeOf, sendJson } from "../api/client";
import { fillPath } from "../api/paths";
import { reportError } from "../api/report-error";
import { clickCall, useCatalog } from "../catalog/context";
import { StateView } from "../ui/StateView";
import { useReceiptProblem } from "../catalog/receipt-problem";
import { labelChoices, useLabels } from "../labels/use-labels";
import { parseInline, plainText } from "../markdown/parse";
import { PlanPicker } from "../plans/PlanPicker";

export const ANSWERS = ["approve", "reject", "answer", "later", "follow-up", "ignore"] as const;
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
  answer: STATE_COLOURS[DECISION_STATES.answered],
  later: STATE_COLOURS[DECISION_STATES.later],
  "follow-up": STATE_COLOURS[DECISION_STATES.followUp],
  ignore: STATE_COLOURS[DECISION_STATES.ignored],
};

export interface ProjectDecision extends Decision {
  readonly projectId: string;
  readonly projectName: string;
}

/** The list a filed shift kept its decisions in before each had a file of its own. */
const DECISION_LIST = "/parking-lot.md";

/** Whether a decision is still an entry of such a list. It is read like any other, and takes an answer or a label once it has a file. */
export const isListed = (decision: Decision): boolean => decision.path.endsWith(DECISION_LIST);

export const decisionKey = (decision: ProjectDecision): string => `${decision.projectId}-${decision.id}`;

/** The item a decision came up in, as its shift's list names it, else in the words of its record; empty when there is only the item's id, which names nothing to a person. */
export const itemWords = (decision: Decision): string => plainText(parseInline(decision.itemTitle ?? (/\s/.test(decision.item) ? decision.item : "")));

/** The item a decision came up in, by its id when nothing names it. */
export const itemName = (decision: Decision): string => itemWords(decision) || decision.item;

/**
 * Answers a decision nobody answered yet: one answered since, in another window or by a conversation, keeps that answer and this one is refused.
 * With `change` it takes the place of the answer the decision has, which stays in its record.
 */
export const answerDecision = (projectId: string, decisionId: string, answer: Answer, note: string, plan: string, change = false) =>
  sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decision, { projectId, decisionId }), "POST", {
    answer,
    ...(change ? {} : { submission: crypto.randomUUID() }),
    ...(note === "" ? {} : { note }),
    ...(answer === "follow-up" ? { plan } : {}),
  });

/** What the form of an answer holds. */
export interface AnswerFields {
  readonly answer: Answer;
  readonly note: string;
  readonly plan: string;
  /** The priority to set with the answer; null leaves the decision's own. */
  readonly priority: string | null;
}

export const NEW_ANSWER: AnswerFields = { answer: "approve", note: "", plan: "", priority: null };

/** Whether an answer says all it must: a follow-up names its plan, and an answer in words has some. */
const isWhole = ({ answer, note, plan }: AnswerFields): boolean => (answer !== "follow-up" || plan.trim() !== "") && (answer !== "answer" || note.trim() !== "");

/** The field below the answers, by what it holds: the reason the shift reads, the answer itself, or a note. */
const WORDS_LABEL = { reject: "answer.why", answer: "answer.answer" } as const;
const wordsLabel = (answer: Answer) => (answer === "reject" || answer === "answer" ? WORDS_LABEL[answer] : "answer.note");

export interface AnswerFormState {
  readonly fields: AnswerFields;
  readonly onChange: (fields: AnswerFields) => void;
}

/**
 * The controls that answer an open decision: the answers, each saying what it does, the note
 * (for a rejection, the reason the shift reads), and the plan a follow-up joins or starts. `initial` is the
 * answer chosen when the form opens; `change` gives an answered decision another one; with `form`, what it holds is kept outside it, where a conversation fills it too.
 */
export const AnswerForm = ({ decision, onAnswered, initial = "approve", change = false, form }: Readonly<{ decision: ProjectDecision; onAnswered: () => void; initial?: Answer | undefined; change?: boolean; form?: AnswerFormState | undefined }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const labels = useLabels(decision.projectId);
  const [own, setOwn] = useState<AnswerFields>({ ...NEW_ANSWER, answer: initial });
  const { fields, onChange } = form ?? { fields: own, onChange: setOwn };
  const { answer, note, plan } = fields;
  const priority = fields.priority ?? decision.priority ?? "";
  const set = (change: Partial<AnswerFields>) => { onChange({ ...fields, ...change }); };
  const hints = useId();
  const followUp = answer === "follow-up";
  const submission = useMutation({
    mutationFn: () => catalog.execute(clickCall(ANSWER_ACTION, { projectId: decision.projectId, decisionId: decision.id, answer, note, ...(followUp ? { plan: plan.trim(), newPlan: true } : { plan: "" }), ...(change ? { change } : {}), ...(fields.priority === null ? {} : { priority: fields.priority }) })),
    // Told by the save itself, not the form: a list that keeps its answered decisions swaps the form for the answer first.
    onSuccess: (receipt) => { if (receipt.status === RECEIPT_STATUSES.executed) onAnswered(); },
    onError: (error) => { reportError(error, ANSWER_ACTION); },
  });
  /** Why the answer did not go through: the request failed, or the catalog refused it. Null when it did, or is not sent yet. */
  const answerError = (): string | null => {
    if (submission.error !== null) return tCommon(`errors.${errorCodeOf(submission.error)}`);
    if (submission.data !== undefined && submission.data.status !== RECEIPT_STATUSES.executed) return problemOf(submission.data);
    return null;
  };
  const error = answerError();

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
              onClick={() => { set({ answer: value }); }}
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
      {followUp && <PlanPicker projectId={decision.projectId} label={t("answer.plan")} value={plan} onChange={(value) => { set({ plan: value }); }} />}
      <Textarea
        label={t(wordsLabel(answer))}
        value={note}
        onChange={(event) => { set({ note: event.currentTarget.value }); }}
        autosize
        minRows={1}
        data-autofocus={answer === "reject" ? true : undefined}
      />
      <Group justify="space-between" align="flex-end">
        {labels.priorities.length === 0 ? (
          <span />
        ) : (
          <Select
            size="xs"
            w={170}
            label={tCommon("labels.priority")}
            data={[{ value: "", label: tCommon("labels.none") }, ...labelChoices(labels.priorities, priority === "" ? [] : [priority])]}
            value={priority}
            allowDeselect={false}
            onChange={(value) => { set({ priority: value ?? "" }); }}
          />
        )}
        <Button color={ANSWER_COLOURS[answer]} onClick={() => { submission.mutate(); }} disabled={!isWhole(fields)} loading={submission.isPending}>
          {t(`answer.do.${answer}`)}
        </Button>
      </Group>
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
    </Stack>
  );
};
