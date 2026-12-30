import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { type ReviewAssignment, type ShiftChecks, type ShiftQuestions, ASK_TIMEOUTS, CANDIDATES_MAX, CHECK_TIMES, COMMIT_POLICIES, PLAN_PLACES, REVIEW_CHOICES } from "@contracts/plans";
import { COMPETITION_PACES } from "@contracts/shifts";
import { STRATEGIES } from "@contracts/timeline";
import { isRecord, projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { noted } from "@shared/agents/use-seat-asked";
import { ITEM, refOf } from "@shared/items/arguments";
import { assignItem, assignItemIds, readPlan } from "../api";
import { PLAN_ACTIONS } from "../action-keys";
import { itemIn } from "../item-ref";
import { ASSIGNMENT_SCHEMA, assignmentGiven } from "../assignment-arguments";
import { reviewerSaid } from "../assignments/lines";
import { type Arguments, PLAN, ROLE_ARGUMENTS, judgeGiven, rolesGiven } from "./plan-arguments";
import { changedIn } from "./told";
import { usePlanChanged, usePlacing, usePlanEdit } from "./use-plan-edits";

/** How the shift of a plan works, and who coordinates, builds, reviews and judges its items. */
export const TeamActions = () => {
  const client = useQueryClient();
  const changed = usePlanChanged();
  const { placing, seatAsked } = usePlacing();

  usePlanEdit(PLAN_ACTIONS.shift, ACTION_KINDS.write, "Set how a waiting plan's shift works: when its checks run, what happens to a question only the person can answer, how long it may last, and whether its work is committed and pushed. One left out stays. It reaches that shift alone; say its effect in a line.", {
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
      properties: { ask: { type: "boolean" }, minutes: { type: ["integer", "null"], minimum: 1 }, onTimeout: { type: "string", enum: [...ASK_TIMEOUTS] } },
      required: ["ask"],
      additionalProperties: false,
    },
    hours: { type: "integer", minimum: 0, description: "The most whole hours it may last; 0 for no limit." },
    commit: { type: "boolean", description: "true: the agent commits its work, as many commits as it judges unless the contract says. false: it leaves every change uncommitted for the person to review." },
    push: { type: "boolean", description: "true: the agent pushes what it commits, never with force. false: it pushes nothing, except where an item says to." },
    bugs: { type: "boolean", description: "true: the agent fixes every bug it finds on the way. false: it fixes only bugs in the shift's own work, and writes any other in the snag log, left open." },
  }, [], (args) => ({
    op: "shift",
    ...(isRecord(args.checks) ? { checks: args.checks as unknown as ShiftChecks } : {}),
    ...(isRecord(args.questions) ? { questions: args.questions as unknown as ShiftQuestions } : {}),
    ...(args.hours === undefined ? {} : { hours: Number(args.hours) }),
    ...(typeof args.commit === "boolean" ? { commit: args.commit } : {}),
    ...(typeof args.push === "boolean" ? { push: args.push } : {}),
    ...(typeof args.bugs === "boolean" ? { bugs: args.bugs } : {}),
  }));

  usePlanEdit(PLAN_ACTIONS.team, ACTION_KINDS.write, "Set who works a waiting plan's shift: its Coordinator, how many Builders may work at once, and who the Builders are. One left out stays, and null takes it off the plan. Only as the person asked; say it back in a line.", {
    coordinator: ASSIGNMENT_SCHEMA,
    onlyDirects: { type: "boolean", description: "true: the Coordinator only directs its Builders and builds nothing itself. false: it works items too, beside them." },
    builders: {
      type: ["object", "null"],
      properties: {
        atOnce: { type: "integer", minimum: 0, description: "The most that work at the same time; 0 for none." },
        seats: { type: "array", items: { type: "object", properties: { count: { type: "integer", minimum: 1 }, seat: ASSIGNMENT_SCHEMA }, required: ["count", "seat"], additionalProperties: false }, description: "Who they are; none leaves it to the Coordinator." },
      },
      required: ["atOnce"],
      additionalProperties: false,
    },
  }, [], async (args, read, placed) => {
    const { team } = args.coordinator === undefined && args.builders === undefined ? { team: null } : await read();
    const seats = isRecord(args.builders) && Array.isArray(args.builders.seats) ? args.builders.seats.filter(isRecord) : [];
    const entries = await Promise.all(seats.map(async (each) => ({ count: Number(each.count), seat: await assignmentGiven(each.seat, null, placed) })));
    return {
      op: "team",
      ...(args.onlyDirects === undefined ? {} : { onlyDirects: args.onlyDirects === true }),
      ...(args.coordinator === undefined ? {} : { coordinator: await assignmentGiven(args.coordinator, team?.coordinator ?? null, placed) }),
      ...(args.builders === undefined ? {} : { builders: isRecord(args.builders) ? { atOnce: Number(args.builders.atOnce), seats: entries.flatMap(({ count, seat }) => (seat === null ? [] : [{ count, seat }])) } : null }),
    };
  });

  usePlanEdit(PLAN_ACTIONS.roles, ACTION_KINDS.write, "Set who builds, who reviews and what takes over every item of a waiting plan that names nobody. One left out stays.", ROLE_ARGUMENTS, [], async (args, read, placed) => ({ ...(await rolesGiven(args, (await read()).roles, placed)), op: "roles" }));
  usePlanEdit(PLAN_ACTIONS.repositories, ACTION_KINDS.write, "Choose the repositories an item of a waiting plan works in, of those the project works in; none named is all of them.", { item: ITEM, names: { type: "array", items: { type: "string" }, description: "Their names, as plan.read lists them." } }, ["item", "names"], (args) => ({ op: "repositories", item: refOf(args.item), names: textListArgument(args.names, "names") }));
  usePlanEdit(PLAN_ACTIONS.agent, ACTION_KINDS.write, "Write one agent of a waiting plan, and leave every other one as it is: a Judge, a candidate's Builder, a fallback, one of the shift's Builders, or who coordinates, builds or reviews.", {
    at: { type: "string", enum: Object.values(PLAN_PLACES), description: "Which line it is on." },
    item: { ...ITEM, type: ["string", "number", "null"], description: "The item, by its id or place; left out for the plan's own line for every item." },
    entry: { type: ["integer", "null"], minimum: 1, description: "Which one of a list, from 1; left out adds one at the end." },
    was: { type: ["string", "object", "null"], description: "What plan.read says there now, whole. Given, a change somebody made since is not written over." },
    to: { ...ASSIGNMENT_SCHEMA, description: "As builder in plan.assign says it; null takes it off." },
    count: { type: "integer", minimum: 1, description: "For any-builder: how many work as it." },
  }, ["at", "to"], async (args, _read, placed) => {
    const at = Object.values(PLAN_PLACES).find((place) => place === args.at);
    if (at === undefined) throw new Error("at must be one of the plan's places");
    const was = args.was as ReviewAssignment | null | undefined;
    const kept = args.to === REVIEW_CHOICES.none || JSON.stringify(args.to) === JSON.stringify(was);
    return {
      op: "agent",
      at,
      ...(args.item === undefined || args.item === null ? {} : { item: refOf(args.item) }),
      ...(args.entry === undefined || args.entry === null ? {} : { entry: Number(args.entry) }),
      ...(was === undefined ? {} : { was }),
      to: kept ? (args.to as ReviewAssignment | null) : await assignmentGiven(args.to, reviewerSaid(was), placed),
      ...(args.count === undefined ? {} : { count: Number(args.count) }),
    };
  });
  usePlanEdit(PLAN_ACTIONS.atOnce, ACTION_KINDS.write, "Set how many Builders of a waiting plan may work at the same time; the named ones stay. 0 is no Builders, and null leaves it to the contract: both take the named ones out.", { atOnce: { type: ["integer", "null"], minimum: 0 } }, ["atOnce"], (args) => ({ op: "at-once", atOnce: args.atOnce === null ? null : Number(args.atOnce) }));
  usePlanEdit(PLAN_ACTIONS.commits, ACTION_KINDS.write, "Choose who commits what the Builders of a waiting plan make: the Builders as they work, or the Coordinator on the same branches once it reviewed them. Null takes the choice off.", { commits: { type: ["string", "null"], enum: [...Object.values(COMMIT_POLICIES), null] } }, ["commits"], (args) => ({ op: "commits", commits: Object.values(COMMIT_POLICIES).find((who) => who === args.commits) ?? null }));
  usePlanEdit(
    PLAN_ACTIONS.compete,
    ACTION_KINDS.write,
    "Set an item's competition in a waiting plan: how many candidates are made of it, who builds each, who judges them and how the winner is found. One left out stays. A lower count takes the named Builders of the candidates past it out, and a count of 1 builds the item once and takes the Judges out too.",
    {
      item: ITEM,
      count: { type: "integer", minimum: 1, maximum: CANDIDATES_MAX },
      pace: { type: "string", enum: Object.values(COMPETITION_PACES) },
      groupSize: { type: "integer", minimum: 1, description: "With groups: how many work at a time." },
      candidates: { type: "array", items: ASSIGNMENT_SCHEMA, description: "Who builds each, in order; null for the item's own Builder." },
      judge: { type: "object", description: "One left out stays.", properties: { person: { type: "boolean", description: "The person has the final say." }, coordinator: { type: "boolean" }, agents: { type: "array", items: ASSIGNMENT_SCHEMA, description: "One entry for each Judge." } }, additionalProperties: false },
      strategy: { type: "string", enum: Object.values(STRATEGIES), description: "coordinator: the Judges recommend and the Coordinator decides. majority: more than half of the Judges. ranked: each ranks every candidate. A vote needs a Judge." },
    },
    ["item"],
    async (args, read, placed) => {
      const item = refOf(args.item);
      const now = (await read()).items.find((each) => each.id === item || each.number === Number(item))?.competition;
      const candidates = Array.isArray(args.candidates) ? await Promise.all(args.candidates.map((each, at) => assignmentGiven(each, now?.candidates[at] ?? null, placed))) : undefined;
      const judge = await judgeGiven(args.judge, now?.judge.agents ?? [], placed);
      const strategy = Object.values(STRATEGIES).find((each) => each === args.strategy);
      return {
        op: "competition",
        item,
        ...(args.count === undefined ? {} : { count: Number(args.count) }),
        ...(args.pace === undefined ? {} : { pace: textArgument(args.pace) }),
        ...(args.groupSize === undefined ? {} : { groupSize: Number(args.groupSize) }),
        ...(candidates === undefined ? {} : { candidates }),
        ...(judge === null ? {} : { judge }),
        ...(strategy === undefined ? {} : { strategy }),
      };
    },
  );

  const assign = async (args: Arguments) => {
    const projectId = requiredTextArgument(args, "projectId");
    const planKey = requiredTextArgument(args, "planKey");
    const named = refOf(args.item);
    const item = itemIn((await readPlan(projectId, planKey)).plan, named);
    // An item still without an id gets one the way Start gives it; its place in the list finds it again.
    const itemId = item.id ?? itemIn((await assignItemIds(projectId, planKey)).plan, item.number).id;
    if (itemId === null) throw new Error(`the item ${String(named)} got no id of its own`);
    const { placed, notes } = placing();
    const { plan: assigned } = await assignItem(projectId, planKey, itemId, await rolesGiven(args, item, placed));
    await changed(projectId);
    return { ...changedIn(projectId, assigned, itemId), ...noted(notes) };
  };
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
            ...ROLE_ARGUMENTS,
          },
          required: ["projectId", "planKey", "item"],
          additionalProperties: false,
        },
      },
      run: assign,
    }),
    [client, seatAsked],
  );

  return null;
};
