import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { ANSWER_ACTION, type OnBehalf } from "@contracts/delegation";
import type { LabelsResponse } from "@contracts/drafts";
import type { DecisionResponse } from "@contracts/plans";
import { DECISION_STATES, PLAN_PATHS } from "@contracts/plans";
import { sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { type Answer, answerDecision, type AnswerFields, ANSWERS, decisionKey, isListed, type ProjectDecision } from "@shared/decisions/answer";
import { LABEL_ACTION } from "@shared/decisions/DecisionLabels";
import { decisionTitle } from "@shared/decisions/DecisionView";
import { refreshDecisions } from "@shared/decisions/refresh";
import { labelKeyOf, labelsQuery, priorityRank } from "@shared/labels/use-labels";
import { NEW_PLAN_ARGUMENT, planMeant } from "@shared/plans/plan-argument";
import { projectById, projectsQuery } from "@shared/projects/use-projects";
import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router";
import { answerEach } from "./answer-each";
import { oneByOnePath } from "./paths";
import { decisionOf, readDecisions } from "./queries";
import { toldOf } from "./told";
import { answeredIn, begin, formOf, keepWalk, leftIn, type Step, stepped, STEPS, type Walk, walkNow } from "./walk";

export const WALK_ACTIONS = { start: "decision.one-by-one", step: "decision.step", fill: "decision.fill", restLater: "decision.rest-later" } as const;
export const NOTICE_DISMISS = "notice.dismiss";

/** How long a conversation's answer stays filled in on the page before it is saved, so the person sees what is sent. */
const SEEN_MS = 700;

const DECISION = { type: "string", description: "The decision's id, as the look-ups and the page give it." } as const;
const FIELDS = {
  answer: { type: "string", enum: [...ANSWERS], description: "approve keeps the default; reject undoes it and needs the reason in note; answer is the person's own words in note; later puts it into a draft, its default in force; follow-up adds it to plan; ignore closes it." },
  note: { type: "string", description: "The person's words: a reason, an answer or a note." },
  plan: { type: "string", description: "For a follow-up: the plan it joins, by name." },
  priority: { type: "string", description: "Its priority by name, such as Low; empty takes it off. A draft made by later carries it." },
} as const;

const noWalk = () => new Error("nothing is being gone through; start with decision.one-by-one");

const walkOpen = (): Walk => {
  const walk = walkNow();
  if (walk === null) throw noWalk();
  return walk;
};

const labelsOf = (client: QueryClient, projectId: string): Promise<LabelsResponse> => client.query(labelsQuery(projectId));

/** The walk as the agent reads it, from the records as they stand. */
const told = async (client: QueryClient, walk: Walk, decisions: readonly ProjectDecision[]) => {
  const projects = await client.query(projectsQuery);
  const at = decisions.find((decision) => decisionKey(decision) === walk.at);
  const labels = at === undefined ? undefined : await labelsOf(client, at.projectId);
  return toldOf(walk, decisions, (projectId) => projectById(projects, projectId)?.path ?? "", () => labels?.priorities ?? []);
};

/**
 * The open decisions to go through: the ones named, in that order, or every one that waits, the most urgent first. No work waits
 * for one filed with its shift, so it is gone through when it is named, or when the walk under way already holds it.
 */
const wantedOf = async (client: QueryClient, decisions: readonly ProjectDecision[], named: readonly string[]): Promise<readonly ProjectDecision[]> => {
  const open = decisions.filter((decision) => decision.state === DECISION_STATES.open && !isListed(decision));
  const isNamed = (decision: ProjectDecision, name: string) => decision.id === name || decisionKey(decision) === name;
  // One answered since is passed by; a name no decision has is a mistake, and says which wait.
  const unknown = named.filter((name) => !decisions.some((decision) => isNamed(decision, name)));
  if (unknown.length > 0) throw new Error(`no decision has the id ${unknown.join(", ")}; ${open.length === 0 ? "none is open" : `the open ones are ${open.map((decision) => `${decision.id} (${decisionTitle(decision)})`).join(", ")}`}`);
  if (named.length > 0) return named.flatMap((name) => open.filter((decision) => isNamed(decision, name)));
  const held = new Set(walkNow()?.order);
  const waiting = open.filter((decision) => !decision.archived || held.has(decisionKey(decision)));
  const ranks = new Map(await Promise.all([...new Set(waiting.map((decision) => decision.projectId))].map(async (projectId) => [projectId, (await labelsOf(client, projectId)).priorities] as const)));
  const rank = (decision: ProjectDecision) => priorityRank(ranks.get(decision.projectId) ?? [], decision.priority);
  return waiting.toSorted((left, right) => rank(left) - rank(right));
};

/**
 * What a click and a conversation do with decisions, on every page: answer one, rank it, and go
 * through the open ones one by one on a page that keeps up with what is said. `beside` keeps the
 * conversation that asked open next to the page it moves to.
 */
export const DecisionActions = ({ beside }: Readonly<{ beside: (onBehalf: OnBehalf) => void }>) => {
  const client = useQueryClient();
  const navigate = useNavigate();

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
      run: async (args, signal, onBehalf) => {
        const projectId = requiredTextArgument(args, "projectId");
        const decisionId = requiredTextArgument(args, "decisionId");
        if (args.answer === "answer" && textArgument(args.note).trim() === "") throw new Error("an answer in words needs them in note");
        const key = `${projectId}-${decisionId}`;
        const priority = args.priority === undefined ? null : labelKeyOf((await labelsOf(client, projectId)).priorities, textArgument(args.priority), "priority", [(await decisionOf(client, projectId, decisionId))?.priority ?? null]);
        const plan = args.answer === "follow-up" ? await planMeant(client, projectId, textArgument(args.plan), args.newPlan) : "";
        const fields: AnswerFields = { answer: args.answer as Answer, note: textArgument(args.note), plan, priority };
        const before = walkNow();
        if (onBehalf.agent !== null && before?.at === key) {
          keepWalk({ ...before, forms: { ...before.forms, [key]: fields } });
          await new Promise((resolve) => { setTimeout(resolve, SEEN_MS); });
          signal.throwIfAborted();
        }
        try {
          if (priority !== null) await setLabels(projectId, decisionId, { priority });
          const result = await answerDecision(projectId, decisionId, fields.answer, fields.note, fields.plan, args.change === true);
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

  useAction(
    () => ({
      descriptor: {
        key: WALK_ACTIONS.start,
        kind: ACTION_KINDS.navigate,
        description: "Go through the open decisions one by one with the person: opens the first one still open and answers with its whole text, its folder and what its form holds. Started again, it goes on where it was left, with the ones passed over. Use it when the person says to go through them.",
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
        const form: AnswerFields = {
          ...formOf(walk, key),
          ...(args.answer === undefined ? {} : { answer: args.answer as Answer }),
          ...(args.note === undefined ? {} : { note: textArgument(args.note) }),
          ...(plan === undefined ? {} : { plan }),
          ...(priority === undefined ? {} : { priority }),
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
      run: async (args) => {
        const walk = walkOpen();
        if (walk.projectId !== textArgument(args.projectId)) throw new Error(`the decisions gone through are those of ${walk.projectId === "" ? "every project" : walk.projectId}`);
        const rest = leftIn(walk, await readDecisions(client, walk.projectId));
        const { failed } = await answerEach(rest, "later");
        await Promise.all([...new Set(rest.map((decision) => decision.projectId))].map(changed));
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
