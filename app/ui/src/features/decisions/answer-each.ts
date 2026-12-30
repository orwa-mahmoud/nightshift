import { reportUnexplained } from "@shared/api/failure";
import { type Answer, answerDecision, type ProjectDecision } from "@shared/decisions/answer";

/** The answers that need no words, so many decisions can take the same one. */
export const BULK_ANSWERS = ["approve", "later", "ignore"] as const satisfies readonly Answer[];
export type BulkAnswer = (typeof BULK_ANSWERS)[number];

/** Gives every decision the same answer, one after another: each is a record of its own, and one that fails leaves the others answered. */
export const answerEach = async (decisions: readonly ProjectDecision[], answer: BulkAnswer, byPerson: boolean, onEach: () => void = () => undefined) => {
  const failures: unknown[] = [];
  for (const decision of decisions) {
    try {
      await answerDecision(decision.projectId, decision.id, { answer, byPerson });
    } catch (error) {
      reportUnexplained(error, `decision.answer:${decision.id}`);
      failures.push(error);
    }
    onEach();
  }
  return { answered: decisions.length - failures.length, failed: failures.length, why: failures[0] };
};
