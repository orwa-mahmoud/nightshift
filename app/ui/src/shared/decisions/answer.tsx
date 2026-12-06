import type { Decision, DecisionResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Drawer, Group, Select, Stack, Text, Textarea, Title } from "@mantine/core";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ApiError, sendJson } from "../api/client";
import { fillPath } from "../api/paths";
import { clickCall, useAction, useCatalog } from "../catalog/context";
import { readableMarkdown } from "../ui/readable-markdown";
import { StateView } from "../ui/StateView";
import { textArgument } from "@shared/catalog/catalog";
import { useReceiptProblem } from "../catalog/receipt-problem";

export const ANSWERS = ["approve", "reject", "follow-up", "ignore"] as const;
type Answer = (typeof ANSWERS)[number];
/** The status of a decision still waiting for its answer. */
export const DECISION_OPEN = "open";

export interface ProjectDecision extends Decision {
  readonly projectId: string;
  readonly projectName: string;
}

export const answerDecision = (projectId: string, decisionId: string, answer: Answer, note: string, plan: string) =>
  sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decision, { projectId, decisionId }), "POST", {
    answer,
    ...(note === "" ? {} : { note }),
    ...(answer === "follow-up" ? { plan } : {}),
  });

/** A parked decision's question and its answer, wherever it is opened. */
export const AnswerDrawer = ({ decision, onClose, plans }: Readonly<{ decision: ProjectDecision | null; onClose: () => void; plans: readonly string[] }>) => {
  const { t } = useTranslation(NAMESPACES.decisions);
  const { t: tCommon } = useTranslation();
  const catalog = useCatalog();
  const problemOf = useReceiptProblem();
  const [answer, setAnswer] = useState<Answer>("approve");
  const [note, setNote] = useState("");
  const [plan, setPlan] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  if (decision === null) return <Drawer opened={false} onClose={onClose} />;
  const send = () => {
    setError(null);
    catalog
      .execute(clickCall("decision.answer", { projectId: decision.projectId, decisionId: decision.id, answer, note, plan: plan ?? "" }))
      .then(
        (receipt) => {
          if (receipt.status === "executed") onClose();
          else setError(problemOf(receipt));
        },
        (cause: unknown) => { setError(cause instanceof ApiError ? tCommon(`errors.${cause.code}`) : String(cause)); },
      );
  };
  return (
    <Drawer opened onClose={onClose} position="right" size="lg" title={decision.title}>
      <Stack gap="sm">
        <Text size="sm" c="dimmed">
          {decision.projectName} · {decision.run} · {decision.item}
        </Text>
        <Text size="sm" style={{ whiteSpace: "pre-wrap" }} data-testid="decision-text">
          {readableMarkdown(decision.text)}
        </Text>
        <Title order={3} size="h4">
          {t("answer.label")}
        </Title>
        <Select data={ANSWERS.map((value) => ({ value, label: t(`answer.${value}`) }))} value={answer} onChange={(value) => { setAnswer((value) ?? "approve"); }} allowDeselect={false} />
        {answer === "follow-up" && <Select label={t("answer.plan")} data={[...plans]} value={plan} onChange={setPlan} searchable />}
        <Textarea label={t("answer.note")} value={note} onChange={(event) => { setNote(event.currentTarget.value); }} autosize minRows={2} />
        <Group justify="flex-end">
          <Button onClick={send} disabled={answer === "follow-up" && plan === null}>
            {t("answer.send")}
          </Button>
        </Group>
        {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      </Stack>
    </Drawer>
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
        const result = await answerDecision(projectId, String(args.decisionId), args.answer as Answer, textArgument(args.note), textArgument(args.plan));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.decisions(projectId) });
        return result;
      },
    }),
    [ids.join("|")],
  );

};
