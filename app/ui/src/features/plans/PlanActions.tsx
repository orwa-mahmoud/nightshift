import { ACTION_KINDS, NO_ARGUMENTS, type ActionKind } from "@contracts/catalog";
import { ERROR_CODES } from "@contracts/api";
import type { Plan, PlanEdit, PlanItemParts, PlanItemRef, RunChecks, RunQuestions } from "@contracts/plans";
import { ASK_TIMEOUTS, CHECK_TIMES } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { ApiError } from "@shared/api/client";
import { isRecord, projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { assignItem, assignItemIds, createPlan, editPlan, readPlan, seatOfChoice } from "./api";
import { planPagePath } from "./paths";
import { NO_REVIEW } from "./PlanItemCard";

export const PLAN_ACTIONS = {
  create: "plan.create",
  read: "plan.read",
  add: "plan.add-item",
  change: "plan.change-item",
  move: "plan.move-item",
  remove: "plan.remove-item",
  gates: "plan.set-gates",
  section: "plan.set-section",
  run: "plan.set-run",
  assign: "plan.assign",
} as const;

const PLAN = { type: "string", description: "The plan's key, as its link and the look-ups give it." } as const;
const ITEM = { type: ["string", "number"], description: "The item: its id, or its place in the list from 1." } as const;
const REVISION = { type: "string", description: "The revision it was read at. Given, the change is refused when someone changed that part since, and the answer says what it says now." } as const;
const PARTS = {
  what: { type: "string", description: "What to build, as Markdown bullets. What it waits for is a bullet of its own: - After item 2." },
  verify: { type: "string", description: "How it is checked before it counts as done: the commands or the look at the screen." },
  evidence: { type: "string", description: "What shows the work to a reader, such as a screenshot's name." },
  commit: { type: "string", description: "The commit's message." },
} as const;

/** A plan as an agent reads it back after a change: its items with their parts, its gates and what it lacks. */
const toldOf = (projectId: string, plan: Plan, itemId: string | null = null) => ({
  projectId,
  planKey: plan.key,
  plan: plan.name,
  link: planPagePath(projectId, plan.key),
  ...(itemId === null ? {} : { changed: plan.items.find((item) => item.id === itemId)?.number }),
  items: plan.items.map(({ number, id, title, state, what, verify, evidence, commit, revision }) => ({ number, id, title, state, what, verify, evidence, commit, revision })),
  gates: plan.gates,
  sections: plan.sections.map((section) => section.heading),
  lacks: plan.lacks,
  run: plan.run,
});

const refOf = (value: unknown): PlanItemRef => {
  if (typeof value === "number" || (typeof value === "string" && value !== "")) return value;
  throw new Error("item must be an item's id or its place");
};

const PART_NAMES = ["title", "what", "verify", "evidence", "commit"] as const;

const partsOf = (args: Readonly<Record<string, unknown>>): PlanItemParts => Object.fromEntries(PART_NAMES.filter((name) => args[name] !== undefined).map((name) => [name, textArgument(args[name])]));

const revisionOf = (args: Readonly<Record<string, unknown>>) => (args.revision === undefined ? {} : { revision: textArgument(args.revision) });

/** Why an edit did not go through, with what the part says now when someone changed it since. */
const explained = (error: unknown): unknown => {
  if (!(error instanceof ApiError) || error.code !== ERROR_CODES.planChanged || !isRecord(error.body)) return error;
  return new ApiError(error.code, error.status, error.path, error, `It now says:\n${textArgument(error.body.now)}`, error.body);
};

/** What a click and a conversation do with waiting plans, on every page. */
export const PlanActions = () => {
  const client = useQueryClient();

  const changed = (projectId: string, planKey: string) => Promise.all([client.invalidateQueries({ queryKey: QUERY_KEYS.plan(projectId, planKey) }), client.invalidateQueries({ queryKey: QUERY_KEYS.plans(projectId) })]);

  /** An action that makes one edit to a plan its arguments name. */
  const useEdit = (key: string, kind: ActionKind, description: string, properties: Readonly<Record<string, unknown>>, required: readonly string[], editOf: (args: Readonly<Record<string, unknown>>) => PlanEdit): void => {
    useAction(
      () => ({
        descriptor: {
          key,
          kind,
          description,
          projectArgument: "projectId",
          arguments: NO_ARGUMENTS,
          jsonSchema: { type: "object", properties: { projectId: projectIdField(), planKey: PLAN, ...properties }, required: ["projectId", "planKey", ...required], additionalProperties: false },
        },
        run: async (args) => {
          const projectId = requiredTextArgument(args, "projectId");
          const planKey = requiredTextArgument(args, "planKey");
          try {
            const { plan, itemId } = await editPlan(projectId, planKey, editOf(args));
            return toldOf(projectId, plan, itemId);
          } catch (error) {
            throw explained(error);
          } finally {
            await changed(projectId, planKey);
          }
        },
      }),
      [client],
    );
  };

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.create,
        kind: ACTION_KINDS.write,
        description: "Start a new plan with a name, on the project's contract and with no items yet.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(), name: { type: "string", description: "What the plan is about, in a few words." } }, required: ["projectId", "name"], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const { plan } = await createPlan(projectId, requiredTextArgument(args, "name").trim());
        await changed(projectId, plan.key);
        return toldOf(projectId, plan);
      },
    }),
    [client],
  );

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.read,
        kind: ACTION_KINDS.read,
        description: "Read a waiting plan by its parts: each item's text, how it is checked, what shows it and its revision, the gates, and what the plan lacks.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(), planKey: PLAN }, required: ["projectId", "planKey"], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        return toldOf(projectId, (await readPlan(projectId, requiredTextArgument(args, "planKey"))).plan);
      },
    }),
    [],
  );

  useEdit(PLAN_ACTIONS.add, ACTION_KINDS.write, "Add an item to a waiting plan, last or at a place.", { title: { type: "string", description: "What it is, in a few words." }, ...PARTS, place: { type: "integer", minimum: 1, description: "Its place from 1; left out, last." } }, ["title"], (args) => ({
    ...partsOf(args),
    op: "add",
    title: requiredTextArgument(args, "title"),
    ...(args.place === undefined ? {} : { place: Number(args.place) }),
  }));
  useEdit(PLAN_ACTIONS.change, ACTION_KINDS.write, "Change an item of a waiting plan: only the parts named. A part left out stays, an empty one is taken off.", { item: ITEM, title: { type: "string", description: "Its new title." }, ...PARTS, revision: REVISION }, ["item"], (args) => ({
    ...partsOf(args),
    ...revisionOf(args),
    op: "change",
    item: refOf(args.item),
  }));
  useEdit(PLAN_ACTIONS.move, ACTION_KINDS.write, "Move an item of a waiting plan to another place. What other items wait for follows it.", { item: ITEM, place: { type: "integer", minimum: 1, description: "Its new place, from 1." } }, ["item", "place"], (args) => ({ op: "move", item: refOf(args.item), place: Number(args.place) }));
  useEdit(PLAN_ACTIONS.remove, ACTION_KINDS.destructive, "Take an item out of a waiting plan, with everything it says.", { item: ITEM, revision: REVISION }, ["item"], (args) => ({ ...revisionOf(args), op: "remove", item: refOf(args.item) }));
  useEdit(PLAN_ACTIONS.gates, ACTION_KINDS.write, "Set the commands a waiting plan's gates run, in place of the ones it lists.", { commands: { type: "array", items: { type: "string" }, description: "Every command, each as it is typed; none for no gate." }, revision: REVISION }, ["commands"], (args) => ({ ...revisionOf(args), op: "gates", commands: textListArgument(args.commands, "commands") }));
  useEdit(PLAN_ACTIONS.section, ACTION_KINDS.write, "Write one section of a waiting plan's contract, the rules every item follows; one that is not there is added, and an empty text takes it out.", { heading: { type: "string", description: "The section's heading, without its marks." }, text: { type: "string", description: "The whole text under it, as Markdown." }, revision: REVISION }, ["heading", "text"], (args) => ({
    ...revisionOf(args),
    op: "section",
    heading: requiredTextArgument(args, "heading"),
    text: textArgument(args.text),
  }));

  useEdit(PLAN_ACTIONS.run, ACTION_KINDS.write, "Set how a waiting plan's run works: when its checks run, what happens to a question only the person can answer, and how long it may last. One left out stays. It reaches that run alone; say its effect in a line.", {
    checks: {
      type: "object",
      description: "When the gates' commands run. All but never also run them at the end.",
      properties: { kind: { type: "string", enum: Object.values(CHECK_TIMES), description: "item: after each item. items and minutes: after every count of them." }, count: { type: ["integer", "null"], minimum: 1 } },
      required: ["kind"],
      additionalProperties: false,
    },
    questions: {
      type: "object",
      description: "ask false: the default ships and work goes on. ask true: the shift asks, waits minutes, then applies the default, defers it and goes on, or keeps waiting.",
      properties: { ask: { type: "boolean" }, minutes: { type: ["integer", "null"], minimum: 1 }, then: { type: "string", enum: [...ASK_TIMEOUTS] } },
      required: ["ask"],
      additionalProperties: false,
    },
    hours: { type: "integer", minimum: 0, description: "The most whole hours it may last; 0 for no limit." },
  }, [], (args) => ({
    op: "run",
    ...(isRecord(args.checks) ? { checks: args.checks as unknown as RunChecks } : {}),
    ...(isRecord(args.questions) ? { questions: args.questions as unknown as RunQuestions } : {}),
    ...(args.hours === undefined ? {} : { hours: Number(args.hours) }),
  }));

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.assign,
        kind: ACTION_KINDS.write,
        description: "Set who builds an item of a waiting plan, who reviews it, and what takes over; an empty value clears it and one left out stays.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            planKey: PLAN,
            item: ITEM,
            worker: { type: "string", description: "`host` or `host model <id>`, or empty to use the project default." },
            review: { type: "string", description: "`host`, `host model <id>`, `none`, or empty to use the default." },
            fallback: { type: "string", description: "Seats in order, separated by `;`, or empty." },
          },
          required: ["projectId", "planKey", "item"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const planKey = requiredTextArgument(args, "planKey");
        const named = refOf(args.item);
        const seat = (value: unknown) => (typeof value === "string" && value !== "" ? seatOfChoice(value) : null);
        const find = (plan: Plan) => plan.items.find((item) => item.id === named || item.number === Number(named));
        const { plan } = await readPlan(projectId, planKey);
        // An item still without an id gets one the way Start gives it; its place in the list finds it again.
        const itemId = find(plan)?.id ?? find((await assignItemIds(projectId, planKey)).plan)?.id ?? null;
        if (itemId === null) throw new Error(`the plan has no item ${String(named)}`);
        const result = await assignItem(projectId, planKey, itemId, {
          ...(args.worker === undefined ? {} : { worker: seat(args.worker) }),
          ...(args.review === undefined ? {} : { review: args.review === NO_REVIEW ? NO_REVIEW : seat(args.review) }),
          ...(args.fallback === undefined ? {} : { fallback: textArgument(args.fallback).split(";").map((part) => part.trim()).filter((part) => part !== "").map(seatOfChoice) }),
        });
        await changed(projectId, planKey);
        return result;
      },
    }),
    [client],
  );

  return null;
};
