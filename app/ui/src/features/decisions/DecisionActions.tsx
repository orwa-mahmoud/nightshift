import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { ANSWER_ACTION, type OnBehalf } from "@contracts/delegation";
import type { DecisionResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import { sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { type Answer, answerDecision, type AnswerFields } from "@shared/decisions/answer";
import { LABEL_ACTION } from "@shared/decisions/DecisionLabels";
import { refreshDecisions } from "@shared/decisions/refresh";
import { labelKeyOf } from "@shared/labels/use-labels";
import { NEW_PLAN_ARGUMENT, planMeant } from "@shared/plans/plan-argument";
import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { decisionOf, readDecisions } from "./queries";
import { answeredIn, keepWalk, walkNow } from "./walk";
import { DECISION, FIELDS, labelsOf } from "./action-fields";
import { WalkActions } from "./WalkActions";
import { told } from "./walk-records";

export const NOTICE_DISMISS = "notice.dismiss";

/** How long a conversation's answer stays filled in on the page before it is saved, so the person sees what is sent. */
const SEEN_MS = 700;

type Arguments = Readonly<Record<string, unknown>>;

/** Where a call sends the correction of a reject: the drafts, the plan it names, or nowhere yet. */
const correctionOf = (args: Arguments): AnswerFields["correction"] => {
  if (args.answer !== "reject") return "";
  if (args.draft === true) return "draft";
  return textArgument(args.plan) === "" ? "" : "plan";
};

/** The answer a call gives, with its plan and its priority looked up; what it still has to say is an error. */
const answerOf = async (client: QueryClient, projectId: string, decisionId: string, args: Arguments): Promise<AnswerFields> => {
  const note = textArgument(args.note);
  if (args.answer === "answer" && note.trim() === "") throw new Error("an answer in words needs them in note");
  // Read only where the answer depends on the record: a priority it has, or a finished shift.
  const current = args.priority !== undefined || args.answer === "reject" ? await decisionOf(client, projectId, decisionId) : undefined;
  const priority = args.priority === undefined ? null : labelKeyOf((await labelsOf(client, projectId)).priorities, textArgument(args.priority), "priority", [current?.priority ?? null]);
  const correction = correctionOf(args);
  const plan = args.answer === "follow-up" || correction === "plan" ? await planMeant(client, projectId, textArgument(args.plan), args.newPlan) : "";
  if (args.answer === "reject" && correction === "" && current?.shiftFinished === true) throw new Error("say where the correction goes: a plan, or the drafts");
  return { answer: args.answer as Answer, note, plan, priority, correction };
};

/**
 * What a click and a conversation do with decisions, on every page: answer one, rank it, and go
 * through the open ones one by one on a page that keeps up with what is said. `beside` keeps the
 * conversation that asked open next to the page it moves to.
 */
export const DecisionActions = ({ beside }: Readonly<{ beside: (onBehalf: OnBehalf) => void }>) => {
  const client = useQueryClient();

  const changed = (projectId: string) => refreshDecisions(client, projectId);
  const setLabels = (projectId: string, decisionId: string, labels: { readonly priority?: string; readonly tags?: readonly string[] }) => sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decisionLabels, { projectId, decisionId }), "POST", labels);

  useAction(
    () => ({
      descriptor: {
        key: ANSWER_ACTION,
        kind: ACTION_KINDS.write,
        description: "Answer a parked decision with what the person said, on any page. While going one by one it shows the result and opens the next.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(), decisionId: DECISION, ...FIELDS, newPlan: NEW_PLAN_ARGUMENT, change: { type: "boolean", description: "true gives an answered decision another answer; the earlier one stays in its record. Only when the person asks to change it." } }, required: ["projectId", "decisionId", "answer"], additionalProperties: false },
      },
      run: async (args, signal, onBehalf, byPerson) => {
        const projectId = requiredTextArgument(args, "projectId");
        const decisionId = requiredTextArgument(args, "decisionId");
        const key = `${projectId}-${decisionId}`;
        const fields = await answerOf(client, projectId, decisionId, args);
        const before = walkNow();
        if (onBehalf.agent !== null && before?.at === key) {
          keepWalk({ ...before, forms: { ...before.forms, [key]: fields } });
          await new Promise((resolve) => { setTimeout(resolve, SEEN_MS); });
          signal.throwIfAborted();
        }
        try {
          if (fields.priority !== null) await setLabels(projectId, decisionId, { priority: fields.priority });
          const result = await answerDecision(projectId, decisionId, { answer: fields.answer, note: fields.note, plan: fields.plan, change: args.change === true, draft: fields.correction === "draft", byPerson });
          const walk = walkNow();
          if (walk?.order.includes(key) !== true) return result;
          const decisions = await readDecisions(client, walk.projectId);
          const next = answeredIn(walk, key, decisions);
          keepWalk(next);
          return await told(client, next, decisions);
        } finally {
          // Also after a refusal: another answer may have taken effect first.
          await changed(projectId);
        }
      },
    }),
    [client],
  );

  useAction(
    () => ({
      descriptor: {
        key: NOTICE_DISMISS,
        kind: ACTION_KINDS.write,
        description: "Dismiss notices of a project: they leave the Decisions page, and their records stay. A notice is information; a decision is answered with decision.answer instead.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: { projectId: projectIdField(), noticeIds: { type: "array", items: { type: "string" }, description: "The notices, by id." } },
          required: ["projectId", "noticeIds"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        try {
          for (const decisionId of textListArgument(args.noticeIds, "noticeIds")) await sendJson<DecisionResponse>(fillPath(PLAN_PATHS.decision, { projectId, decisionId }), "POST", { answer: "dismiss" });
        } finally {
          await changed(projectId);
        }
        return { dismissed: true };
      },
    }),
    [client],
  );

  useAction(
    () => ({
      descriptor: {
        key: LABEL_ACTION,
        kind: ACTION_KINDS.write,
        description: "Set a decision's priority or its tags, answered or not, on any page. It answers nothing.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            decisionId: DECISION,
            priority: { type: "string", description: "Its priority by name; empty takes it off. Left out, it stays." },
            tags: { type: "array", items: { type: "string" }, description: "All the tags it carries, by name; left out, they stay." },
          },
          required: ["projectId", "decisionId"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const decisionId = requiredTextArgument(args, "decisionId");
        const labels = await labelsOf(client, projectId);
        const decision = await decisionOf(client, projectId, decisionId);
        const result = await setLabels(projectId, decisionId, {
          ...(args.priority === undefined ? {} : { priority: labelKeyOf(labels.priorities, textArgument(args.priority), "priority", [decision?.priority ?? null]) }),
          ...(args.tags === undefined ? {} : { tags: textListArgument(args.tags, "tags").map((tag) => labelKeyOf(labels.tags, tag, "tag", decision?.tags)) }),
        });
        await changed(projectId);
        return result;
      },
    }),
    [client],
  );

  return <WalkActions beside={beside} />;
};
