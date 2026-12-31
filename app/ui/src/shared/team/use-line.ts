import type { ReviewAssignment } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useActionClick } from "@shared/catalog/use-action-click";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useListInHand } from "./context";
import { agentEditAt, type LineRef } from "./lines";
import { useAgentWords } from "./use-words";

/** Writes one line of the list in hand as it is chosen, through the same action a conversation calls: whether it is on its way, and what was not written and why. */
export const useLine = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, list, plan } = useListInHand();
  const words = useAgentWords(projectId);
  const { send, pending, problem } = useActionClick(list.actions.agent);
  const [last, setLast] = useState<LineRef | null>(null);
  const write = (ref: LineRef, next: ReviewAssignment | null) => {
    setLast(ref);
    send({ ...list.on, ...agentEditAt(plan, ref, next) });
  };
  return { write, pending, problem: problem === null || last === null ? problem : `${t("agents.notWritten", { name: words.role(last) })} ${problem}` };
};
