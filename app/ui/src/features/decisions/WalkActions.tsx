import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { OnBehalf } from "@contracts/delegation";
import { projectIdField, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { type Answer, type AnswerFields, decisionKey } from "@shared/decisions/answer";
import { refreshDecisions } from "@shared/decisions/refresh";
import { labelKeyOf } from "@shared/labels/use-labels";
import { NEW_PLAN_ARGUMENT, planMeant } from "@shared/plans/plan-argument";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router";
import { answerEach } from "./answer-each";
import { oneByOnePath } from "./paths";
import { readDecisions } from "./queries";
import { begin, formOf, keepWalk, leftIn, type Step, stepped, STEPS, walkNow } from "./walk";
import { DECISION, FIELDS, labelsOf } from "./action-fields";
import { told, walkOpen, wantedOf } from "./walk-records";

export const WALK_ACTIONS = { start: "decision.one-by-one", step: "decision.step", fill: "decision.fill", restLater: "decision.rest-later" } as const;

/** Where filling in the form sends the correction of a reject; nothing when the call does not say. */
const correctionIn = (args: Readonly<Record<string, unknown>>, held: AnswerFields, plan: string | undefined): Partial<Pick<AnswerFields, "correction">> => {
  if (args.draft === true) return { correction: "draft" };
  const rejects = args.answer === "reject" || held.answer === "reject";
  return rejects && plan !== undefined && plan !== "" ? { correction: "plan" } : {};
};

/** Going through the open decisions one by one, on a page that keeps up with what is said. */
export const WalkActions = ({ beside }: Readonly<{ beside: (onBehalf: OnBehalf) => void }>) => {
  const client = useQueryClient();
  const navigate = useNavigate();

  useAction(
    () => ({
      descriptor: {
        key: WALK_ACTIONS.start,
        kind: ACTION_KINDS.navigate,
        description: "Go through the open decisions one by one with the person: opens the first one still open and answers with its whole text, its folder and what its form holds. Started again, it goes on where it was left, with the ones passed over, unless decisionIds leaves some of those out. Use it when the person says to go through them.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: { ...projectIdField(), description: "One project's id; empty for every project." },
            decisionIds: { type: "array", items: { type: "string" }, description: "Only these, in this order; left out, every open one, the most urgent first." },
          },
          required: ["projectId"],
          additionalProperties: false,
        },
      },
      run: async (args, _signal, onBehalf) => {
        const projectId = textArgument(args.projectId);
        const decisions = await readDecisions(client, projectId);
        const wanted = await wantedOf(client, decisions, args.decisionIds === undefined ? [] : textListArgument(args.decisionIds, "decisionIds"));
        if (wanted.length === 0) return { finished: true, stillOpen: [], detail: "no decision is open there" };
        const walk = begin(walkNow(), projectId, wanted, decisions);
        keepWalk(walk);
        beside(onBehalf);
        await navigate(oneByOnePath(projectId));
        return told(client, walk, decisions);
      },
    }),
    [client, navigate, beside],
  );

  useAction(
    () => ({
      descriptor: {
        key: WALK_ACTIONS.step,
        kind: ACTION_KINDS.navigate,
        description: "Move while going one by one. here: say what the page shows now, as the person may have clicked; next; back; skip: leave this one open and come back to it later; stop: end and say what was decided, what joined a plan, what became a draft and what is still open.",
        arguments: { type: "object", properties: { to: { type: "string", enum: [...STEPS], description: "Where to." } }, required: ["to"], additionalProperties: false },
      },
      run: async (args) => {
        const before = walkOpen();
        const decisions = await readDecisions(client, before.projectId);
        const walk = stepped(walkNow() ?? before, args.to as Step, decisions);
        keepWalk(walk);
        return told(client, walk, decisions);
      },
    }),
    [client],
  );

  useAction(
    () => ({
      descriptor: {
        key: WALK_ACTIONS.fill,
        kind: ACTION_KINDS.navigate,
        description: "While going one by one, fill in the page's form as the person speaks, without saving: what they lean to, their note, the plan, the priority. A field left out stays. Save it with decision.answer once they are sure.",
        arguments: { type: "object", properties: { decisionId: DECISION, ...FIELDS, newPlan: NEW_PLAN_ARGUMENT }, required: ["decisionId"], additionalProperties: false },
      },
      run: async (args) => {
        const { projectId, at } = walkOpen();
        const shown = (await readDecisions(client, projectId)).find((decision) => decisionKey(decision) === at);
        if (shown === undefined || shown.id !== args.decisionId) {
          const now = shown === undefined ? "no decision" : `the decision ${shown.id}`;
          throw new Error(`the page shows ${now} now; read it with decision.step here`);
        }
        const priority = args.priority === undefined ? undefined : labelKeyOf((await labelsOf(client, shown.projectId)).priorities, textArgument(args.priority), "priority", [shown.priority]);
        // An empty plan takes the one filled in out again; any other is one that waits, unless a new one is asked for.
        const named = args.plan === undefined ? undefined : textArgument(args.plan);
        const plan = named === undefined || named === "" ? named : await planMeant(client, shown.projectId, named, args.newPlan);
        const walk = walkOpen();
        const key = decisionKey(shown);
        const held = formOf(walk, key);
        const form: AnswerFields = {
          ...held,
          ...(args.answer === undefined ? {} : { answer: args.answer as Answer }),
          ...(args.note === undefined ? {} : { note: textArgument(args.note) }),
          ...(plan === undefined ? {} : { plan }),
          ...(priority === undefined ? {} : { priority }),
          ...correctionIn(args, held, plan),
        };
        keepWalk({ ...walk, forms: { ...walk.forms, [key]: form } });
        return { decisionId: shown.id, form };
      },
    }),
    [client],
  );

  useAction(
    () => ({
      descriptor: {
        key: WALK_ACTIONS.restLater,
        kind: ACTION_KINDS.write,
        description: "While going one by one, do the rest later: put every one still open into a draft of its own, each default in force, and end. Answers with what it all came to.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: { ...projectIdField(), description: "The project being gone through, as its answer gives it; empty for every project." } }, required: ["projectId"], additionalProperties: false },
      },
      run: async (args, _signal, _onBehalf, byPerson) => {
        const walk = walkOpen();
        if (walk.projectId !== textArgument(args.projectId)) throw new Error(`the decisions gone through are those of ${walk.projectId === "" ? "every project" : walk.projectId}`);
        const rest = leftIn(walk, await readDecisions(client, walk.projectId));
        const { failed } = await answerEach(rest, "later", byPerson);
        await Promise.all([...new Set(rest.map((decision) => decision.projectId))].map((projectId) => refreshDecisions(client, projectId)));
        const decisions = await readDecisions(client, walk.projectId);
        const over = stepped(walkNow() ?? walk, "stop", decisions);
        keepWalk(over);
        return { failed, ...(await told(client, over, decisions)) };
      },
    }),
    [client],
  );

  return null;
};
