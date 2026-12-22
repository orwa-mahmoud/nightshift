import type { GivenAnswer, HeldCall } from "@contracts/catalog";
import { APPROVAL_MODES, ASK_ANSWERS, isLasting } from "@contracts/catalog";
import type { AnswerAskRequest } from "@contracts/chat";
import { DELEGATION_LEVELS } from "@contracts/delegation";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { Button, Group, Text } from "@mantine/core";
import { useFailureText } from "@shared/api/failure";
import { reportError } from "@shared/api/report-error";
import { refreshDelegations } from "@shared/delegation/api";
import { allowableOf, useChangeWords } from "@shared/delegation/change-words";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import classes from "./approval.module.css";
import { answerHeld } from "./asks";

type SendAnswer = (answer: AnswerAskRequest) => Promise<unknown>;

/** Answers one held call; a yes beyond this once goes with what it allows, so any other call it covers goes ahead too. */
const useAnswer = (ask: HeldCall, sendAnswer: SendAnswer) => {
  const client = useQueryClient();
  const allowable = ask.sessionId === null || ask.mode === APPROVAL_MODES.draft ? null : allowableOf(ask.call, ask.descriptor, ask.projectId);
  const answering = useMutation({
    mutationFn: (answer: GivenAnswer) => {
      const lasts = answer === ASK_ANSWERS.conversation || answer === ASK_ANSWERS.always;
      if (allowable === null || !lasts) return sendAnswer({ answer });
      const conversation = answer === ASK_ANSWERS.conversation ? ask.sessionId : null;
      return sendAnswer({ answer, delegation: { representative: ask.onBehalf?.representative ?? null, projects: [allowable.projectId], actions: allowable.actions, decisions: allowable.decisions, level: DELEGATION_LEVELS.execute, conversation } });
    },
    onSuccess: () => { refreshDelegations(client); },
    onSettled: () => client.invalidateQueries({ queryKey: QUERY_KEYS.asks }),
    onError: (error) => { reportError(error, `approval:${ask.call.key}`); },
  });
  return { allowable, answering };
};

/** The person's answers to one held call, and what a yes beyond this once would cover. */
export const useApprovalAnswers = (ask: HeldCall, sendAnswer: SendAnswer = (answer) => answerHeld(ask.callId, answer)) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tDelegation } = useTranslation(NAMESPACES.delegation);
  const failureText = useFailureText();
  const says = useChangeWords();
  const projects = useProjects();
  const { allowable, answering } = useAnswer(ask, sendAnswer);
  const draft = ask.mode === APPROVAL_MODES.draft;
  const busy = answering.isPending;
  const answer = (given: GivenAnswer) => ({ loading: busy && answering.variables === given, disabled: busy, onClick: () => { answering.mutate(given); } });
  const covers = allowable === null ? "" : t("covers", { kind: allowable.kind === null ? says(ask.call.key, ask.descriptor.description) : t(`kinds.${allowable.kind}`), project: projectById(projects.data, allowable.projectId)?.name ?? "" });
  return {
    decline: () => { if (!busy) answering.mutate(ASK_ANSWERS.declined); },
    answers: (
      <>
        <Button size="sm" variant="default" {...answer(ASK_ANSWERS.declined)}>{draft ? tDelegation("draft.discard") : t("decline")}</Button>
        <Button size="sm" {...answer(ASK_ANSWERS.once)}>{draft ? tDelegation("draft.send") : t("once")}</Button>
        {allowable !== null && <Button size="sm" variant="light" {...answer(ASK_ANSWERS.conversation)}>{t("conversation")}</Button>}
      </>
    ),
    foot: (
      <>
        {answering.error !== null && <Text size="sm" c="red" role="alert">{failureText(answering.error)}</Text>}
        {allowable !== null && (
          <Group justify="space-between" gap="xs" className={classes.reach}>
            <Text size="xs" c="dimmed" className={classes.reachText}>{covers}</Text>
            <Button size="compact-xs" variant="subtle" color="gray" {...answer(ASK_ANSWERS.always)}>{t("always")}</Button>
          </Group>
        )}
        {!draft && ask.sessionId !== null && allowable === null && isLasting(ask.descriptor) && <Text size="xs" c="dimmed" className={classes.reach}>{t("asksEachTime")}</Text>}
      </>
    ),
  };
};
