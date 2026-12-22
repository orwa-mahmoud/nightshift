import { DECISION_STATES } from "@contracts/plans";
import { decisionKey, type ProjectDecision } from "@shared/decisions/answer";
import { useState } from "react";

/**
 * The decisions answered since the page opened, the latest last, whoever answered them and in
 * whichever window: a list of the open ones no longer holds them. One that is open again leaves.
 */
export const useAnsweredHere = (decisions: readonly ProjectDecision[]): readonly ProjectDecision[] => {
  const [seen, setSeen] = useState<{ readonly open: readonly string[]; readonly answered: readonly string[] }>({ open: [], answered: [] });
  const byKey = new Map(decisions.map((decision) => [decisionKey(decision), decision]));
  const open = decisions.filter((decision) => decision.state === DECISION_STATES.open).map(decisionKey);
  if (open.join("|") !== seen.open.join("|")) {
    const stillOpen = new Set(open);
    const left = seen.open.filter((key) => !stillOpen.has(key) && byKey.has(key));
    setSeen({ open, answered: [...seen.answered.filter((key) => !stillOpen.has(key)), ...left] });
  }
  return seen.answered.flatMap((key) => byKey.get(key) ?? []);
};
