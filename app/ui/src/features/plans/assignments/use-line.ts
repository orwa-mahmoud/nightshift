import type { Plan, ReviewAssignment } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { PLAN_ACTIONS } from "../action-keys";
import { agentEditAt, type LineRef } from "./lines";
import { useAgentWords } from "./use-words";

/** Writes one line of a plan as it is chosen, through the same action a conversation calls: whether it is on its way, and what was not written and why. */
export const useLine = (projectId: string, plan: Plan) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const words = useAgentWords(projectId);
  const { send, pending, problem } = useActionClick(PLAN_ACTIONS.agent);
  const [last, setLast] = useState<LineRef | null>(null);
  const write = (ref: LineRef, next: ReviewAssignment | null) => {
    setLast(ref);
    send({ projectId, planKey: plan.key, ...agentEditAt(plan, ref, next) });
  };
  return { write, pending, problem: problem === null || last === null ? problem : `${t("agents.notWritten", { name: words.role(last) })} ${problem}` };
};
