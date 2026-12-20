import type { Label } from "@contracts/drafts";
import { DECISION_STATES } from "@contracts/plans";
import { type AnswerFields, decisionKey, type ProjectDecision } from "@shared/decisions/answer";
import { decisionTitle } from "@shared/decisions/DecisionView";
import { type WentTo, wentTo } from "@shared/decisions/went-to";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { formOf, leftIn, queueOf, type Walk } from "./walk";

/** What a walk came to, from the records: each decision by where its answer left it. */
export const outcomesOf = (walk: Walk, decisions: readonly ProjectDecision[]) => {
  const all = queueOf(walk, decisions);
  const took = (kind: WentTo["kind"]) => all.flatMap((decision) => { const to = wentTo(decision); return to?.kind === kind ? [{ decision, to }] : []; });
  return {
    decided: all.filter((decision) => decision.state !== DECISION_STATES.open && wentTo(decision) === null),
    plans: took("plan"),
    drafts: took("draft"),
    open: leftIn(walk, decisions),
  };
};

const result = (decision: ProjectDecision) => ({ decision: decisionTitle(decision), state: decision.state, ...(decision.answer === "" ? {} : { said: decision.answer }), ...(wentTo(decision) === null ? {} : { wentTo: wentTo(decision) }) });

/** The walk as an agent reads it: what the page shows now, or what it all came to. */
export const toldOf = (walk: Walk, decisions: readonly ProjectDecision[], folderOf: (projectId: string) => string, prioritiesOf: (projectId: string) => readonly Label[]) => {
  const queue = queueOf(walk, decisions);
  const now = queue.find((decision) => decisionKey(decision) === walk.at);
  const last = queue.find((decision) => decisionKey(decision) === walk.last);
  const came = outcomesOf(walk, decisions);
  if (now === undefined) {
    return { finished: true, goingThrough: walk.projectId, decided: came.decided.map(result), joinedPlans: came.plans.map(({ decision }) => result(decision)), becameDrafts: came.drafts.map(({ decision }) => result(decision)), stillOpen: came.open.map(decisionTitle) };
  }
  const filled: AnswerFields = formOf(walk, walk.at ?? "");
  return {
    finished: false,
    goingThrough: walk.projectId,
    position: queue.indexOf(now) + 1,
    of: queue.length,
    stillOpen: came.open.length,
    ...(last === undefined ? {} : { justSaved: result(last) }),
    onThePage: {
      projectId: now.projectId,
      decisionId: now.id,
      project: now.projectName,
      folder: folderOf(now.projectId),
      title: decisionTitle(now),
      text: readableMarkdown(now.text),
      shift: now.shift,
      item: now.item,
      parked: now.created,
      state: now.state,
      priority: now.priority,
      priorities: prioritiesOf(now.projectId).map((label) => label.name),
      ...(now.state === DECISION_STATES.open ? { form: filled } : { answered: result(now) }),
    },
  };
};
