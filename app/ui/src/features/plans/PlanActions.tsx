import { ACTION_KINDS, NO_ARGUMENTS, type ActionKind } from "@contracts/catalog";
import { ERROR_CODES } from "@contracts/api";
import type { Assignment, CompetitionJudge, ItemAssignment, Plan, PlanEdit, PlanItemParts, PlanRoles, PlanWorkChange, ReviewAssignment, ShiftChecks, ShiftQuestions, Seat } from "@contracts/plans";
import { ASK_TIMEOUTS, CANDIDATES_MAX, CHECK_TIMES, COMMIT_POLICIES, PLAN_PLACES, REVIEW_CHOICES } from "@contracts/plans";
import { COMPETITION_PACES } from "@contracts/shifts";
import { STRATEGIES } from "@contracts/timeline";
import { EFFORT_SUPPORT } from "@contracts/agents";
import { MODEL_ROLES } from "@contracts/settings";
import { QUERY_KEYS } from "@core/constants";
import { ApiError } from "@shared/api/client";
import { isRecord, nullableTextArgument, projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { standingOf, useAgents, useCanWork, useModelChoices } from "@shared/agents/use-agents";
import { nearestOffered, type Offered, offeredOf, seatOffered } from "@shared/agents/offered-models";
import { useSeatAsked } from "@shared/agents/use-seat-asked";
import { assignItem, assignItemIds, changePlanWork, choiceOfSeat, createPlan, editPlan, readPlan, readPlanAgents, readPlanWork } from "./api";
import { PLAN_ACTIONS } from "./action-keys";
import { ITEM, itemIn, refOf } from "./item-ref";
import { planPagePath } from "./paths";
import { ASSIGNMENT_SCHEMA, assignmentGiven, assignmentsGiven, seatGiven } from "./assignment-arguments";
import { reviewerSaid } from "./assignments/lines";

const PLAN = { type: "string", description: "The plan's key, as its link and the look-ups give it." } as const;
/** Who builds, reviews and takes over, for one item or for every item. */
const ROLE_ARGUMENTS = {
  builder: ASSIGNMENT_SCHEMA,
  review: { ...ASSIGNMENT_SCHEMA, description: "As builder, or `none` for no review." },
  fallback: { type: ["string", "array", "null"], items: ASSIGNMENT_SCHEMA, description: "What takes over, in order, each as builder is and each naming its host; as text, separated by `;`. None clears it." },
} as const;
const REVISION = { type: "string", description: "The revision it was read at. Given, the change is refused when someone changed that part since, and the answer says what it says now." } as const;
const PARTS = {
  what: { type: "string", description: "What to build, as Markdown bullets. What it waits for is a bullet of its own: - After item 2." },
  verify: { type: "string", description: "How it is checked before it counts as done: the commands or the look at the screen." },
  evidence: { type: "string", description: "What shows the work to a reader, such as a screenshot's name." },
  commit: { type: "string", description: "The commit's message." },
} as const;

const namedAs = (projectId: string, plan: Plan) => ({ projectId, planKey: plan.key, plan: plan.name, link: planPagePath(projectId, plan.key) });

/** The plan as it stands, for an edit that needs what it says now. */
const planNow = (projectId: string, planKey: string) => async (): Promise<Plan> => (await readPlan(projectId, planKey)).plan;

const itemTold = ({ number, id, title, state, what, verify, evidence, commit, revision, builder, review, fallback, competition, repositories }: Plan["items"][number]) => ({ number, id, title, state, what, verify, evidence, commit, revision, builder, review, fallback, competition, repositories });

/** How the shift works, with the limit in words: an agent reads a bare 0 as no time at all. */
const shiftTold = (shift: Plan["shift"]) => (shift === null ? null : { ...shift, hours: { ...shift.hours, value: shift.hours.value === 0 ? "no limit" : shift.hours.value } });

/** A plan as an agent reads it: its items with their parts, its gates and what it lacks. */
const toldOf = (projectId: string, plan: Plan) => ({
  ...namedAs(projectId, plan),
  items: plan.items.map(itemTold),
  gates: plan.gates,
  sections: plan.sections.map((section) => section.heading),
  lacks: plan.lacks,
  shift: shiftTold(plan.shift),
  team: plan.team,
  roles: plan.roles,
  repositories: plan.repositories,
});

/** What an agent is told after a change: the item that changed, the others by name, and what the plan lacks now. An agent puts a long answer aside in a file. */
const changedIn = (projectId: string, plan: Plan, itemId: string | null) => {
  const changed = plan.items.find((item) => itemId !== null && item.id === itemId);
  return { ...namedAs(projectId, plan), ...(changed === undefined ? {} : { changed: itemTold(changed) }), items: plan.items.map(({ number, id, title }) => ({ number, id, title })), gates: plan.gates, lacks: plan.lacks, shift: shiftTold(plan.shift), team: plan.team, roles: plan.roles };
};

const PART_NAMES = ["title", "what", "verify", "evidence", "commit"] as const;

const partsOf = (args: Readonly<Record<string, unknown>>): PlanItemParts => Object.fromEntries(PART_NAMES.filter((name) => args[name] !== undefined).map((name) => [name, textArgument(args[name])]));

const revisionOf = (args: Readonly<Record<string, unknown>>) => (args.revision === undefined ? {} : { revision: textArgument(args.revision) });

/** What can be asked for instead of a seat nobody offers. */
const whatIsOffered = (offered: Offered, asked: Seat): string =>
  offered[asked.host] === undefined ? `the agents that can work are ${Object.keys(offered).join(", ")}` : `${asked.host} offers ${JSON.stringify(nearestOffered(offered, asked))}`;

/** Writes a seat a call names as its agent takes it. */
type Placed = (seat: Seat) => Seat;

/** Who a competition's Judges are, as a call names them. */
const judgeGiven = async (value: unknown, now: readonly Assignment[], placed: Placed): Promise<Partial<CompetitionJudge> | null> => {
  if (!isRecord(value)) return null;
  return { ...(typeof value.person === "boolean" ? { person: value.person } : {}), ...(typeof value.coordinator === "boolean" ? { coordinator: value.coordinator } : {}), ...(value.agents === undefined ? {} : { agents: await assignmentsGiven(value.agents, now, placed) }) };
};

/** Why an edit did not go through, with what the part says now when someone changed it since. */
const explained = (error: unknown): unknown => {
  if (!(error instanceof ApiError) || error.code !== ERROR_CODES.planChanged || !isRecord(error.body)) return error;
  return new ApiError(error.code, error.status, error.path, error, `It now says:\n${textArgument(error.body.now)}`, error.body);
};

/** What a click and a conversation do with waiting plans, on every page. */
export const PlanActions = () => {
  const client = useQueryClient();

  const changed = (projectId: string, planKey: string) => Promise.all([client.invalidateQueries({ queryKey: QUERY_KEYS.plan(projectId, planKey) }), client.invalidateQueries({ queryKey: QUERY_KEYS.plans(projectId) })]);

  const canWork = useCanWork();
  const { agents } = useAgents();
  const choices = useModelChoices({ role: MODEL_ROLES.builder });
  const listed: Offered = Object.fromEntries(
    agents.map((agent) => [agent.host, { takesEffort: agent.capabilities.shiftEffort === EFFORT_SUPPORT.native, models: agent.connections.flatMap((connection) => connection.models) }]),
  );
  /** The models to choose from: of an agent nothing stands against, and left on by the person. */
  const on = new Set(choices.map((choice) => choice.value));
  const offered: Offered = Object.fromEntries(
    Object.entries(listed)
      .filter(([host]) => canWork(host))
      .map(([host, { takesEffort, models }]) => [host, { takesEffort, models: models.filter((model) => on.has(choiceOfSeat({ host, model: model.id }) ?? "")) }]),
  );
  const offeredKey = JSON.stringify(offeredOf(offered));
  const seatAsked = useSeatAsked("shift");
  /** Places the seats of one call, and tells it of every model that its agent does not list. */
  const placing = () => {
    const notes = new Set<string>();
    const placed: Placed = (named) => {
      const { seat, note } = seatAsked(named);
      if (note !== null) notes.add(note);
      return seat;
    };
    return { placed, noted: <Told extends object>(told: Told) => (notes.size === 0 ? told : { ...told, notes: [...notes] }) };
  };

  const changeWork = async (args: Readonly<Record<string, unknown>>, change: PlanWorkChange) => {
    const projectId = requiredTextArgument(args, "projectId");
    const planKey = requiredTextArgument(args, "planKey");
    try {
      const { work } = await changePlanWork(projectId, planKey, change);
      return { projectId, planKey, link: planPagePath(projectId, planKey), order: work.order, suggestions: work.suggestions };
    } finally {
      await changed(projectId, planKey);
    }
  };

  /** An action that makes one edit to a plan its arguments name. */
  const useEdit = (key: string, kind: ActionKind, description: string, properties: Readonly<Record<string, unknown>>, required: readonly string[], editOf: (args: Readonly<Record<string, unknown>>, read: () => Promise<Plan>, placed: Placed) => PlanEdit | Promise<PlanEdit>): void => {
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
          const { placed, noted } = placing();
          try {
            const { plan, itemId } = await editPlan(projectId, planKey, await editOf(args, planNow(projectId, planKey), placed));
            return noted(changedIn(projectId, plan, itemId));
          } catch (error) {
            throw explained(error);
          } finally {
            await changed(projectId, planKey);
          }
        },
      }),
      [client, seatAsked],
    );
  };

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.create,
        kind: ACTION_KINDS.write,
        description: "Start a new plan with a name and no items yet, on a plan contract, a plan item template and a profile from the catalogs; each left out is the one in use.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            name: { type: "string", description: "What the plan is about, in a few words." },
            contract: { type: "string", description: "The key of the plan contract it takes, from the plan-contracts catalog." },
            itemTemplate: { type: "string", description: "The key of the plan item template its items take, from the plan-items catalog." },
            profile: { type: "string", description: "The key of the profile its shift works on, from the profiles catalog." },
          },
          required: ["projectId", "name"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const contract = nullableTextArgument(args.contract, "contract");
        const itemTemplate = nullableTextArgument(args.itemTemplate, "itemTemplate");
        const profile = nullableTextArgument(args.profile, "profile");
        const { plan } = await createPlan(projectId, {
          name: requiredTextArgument(args, "name").trim(),
          ...(contract === null ? {} : { contract }),
          ...(itemTemplate === null ? {} : { itemTemplate }),
          ...(profile === null ? {} : { profile }),
        });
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

  useEdit(PLAN_ACTIONS.shift, ACTION_KINDS.write, "Set how a waiting plan's shift works: when its checks run, what happens to a question only the person can answer, how long it may last, and whether its work is committed and pushed. One left out stays. It reaches that shift alone; say its effect in a line.", {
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
  }, [], (args) => ({
    op: "shift",
    ...(isRecord(args.checks) ? { checks: args.checks as unknown as ShiftChecks } : {}),
    ...(isRecord(args.questions) ? { questions: args.questions as unknown as ShiftQuestions } : {}),
    ...(args.hours === undefined ? {} : { hours: Number(args.hours) }),
    ...(typeof args.commit === "boolean" ? { commit: args.commit } : {}),
    ...(typeof args.push === "boolean" ? { push: args.push } : {}),
  }));

  useEdit(PLAN_ACTIONS.team, ACTION_KINDS.write, "Set who works a waiting plan's shift: its Coordinator, how many Builders may work at once, and who the Builders are. One left out stays, and null takes it off the plan. Only as the person asked; say it back in a line.", {
    coordinator: ASSIGNMENT_SCHEMA,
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
      ...(args.coordinator === undefined ? {} : { coordinator: await assignmentGiven(args.coordinator, team?.coordinator ?? null, placed) }),
      ...(args.builders === undefined ? {} : { builders: isRecord(args.builders) ? { atOnce: Number(args.builders.atOnce), seats: entries.flatMap(({ count, seat }) => (seat === null ? [] : [{ count, seat }])) } : null }),
    };
  });
  /** What a call says of who builds, reviews and takes over, over what the lines say now. */
  const rolesGiven = async (args: Readonly<Record<string, unknown>>, now: PlanRoles | undefined, placed: Placed): Promise<Partial<ItemAssignment>> => ({
    ...(args.builder === undefined ? {} : { builder: await assignmentGiven(args.builder, now?.builder ?? null, placed) }),
    ...(args.review === undefined ? {} : { review: args.review === REVIEW_CHOICES.none ? REVIEW_CHOICES.none : await assignmentGiven(args.review, reviewerSaid(now?.review), placed) }),
    ...(args.fallback === undefined ? {} : { fallback: await assignmentsGiven(args.fallback, now?.fallback ?? [], placed) }),
  });
  useEdit(PLAN_ACTIONS.roles, ACTION_KINDS.write, "Set who builds, who reviews and what takes over every item of a waiting plan that names nobody. One left out stays.", ROLE_ARGUMENTS, [], async (args, read, placed) => ({ ...(await rolesGiven(args, (await read()).roles, placed)), op: "roles" }));
  useEdit(PLAN_ACTIONS.repositories, ACTION_KINDS.write, "Choose the repositories an item of a waiting plan works in, of those the project works in; none named is all of them.", { item: ITEM, names: { type: "array", items: { type: "string" }, description: "Their names, as plan.read lists them." } }, ["item", "names"], (args) => ({ op: "repositories", item: refOf(args.item), names: textListArgument(args.names, "names") }));
  useEdit(PLAN_ACTIONS.agent, ACTION_KINDS.write, "Write one agent of a waiting plan, and leave every other one as it is: a Judge, a candidate's Builder, a fallback, one of the shift's Builders, or who coordinates, builds or reviews.", {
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
  useEdit(PLAN_ACTIONS.atOnce, ACTION_KINDS.write, "Set how many Builders of a waiting plan may work at the same time; the named ones stay. 0 is no Builders, and null leaves it to the contract: both take the named ones out.", { atOnce: { type: ["integer", "null"], minimum: 0 } }, ["atOnce"], (args) => ({ op: "at-once", atOnce: args.atOnce === null ? null : Number(args.atOnce) }));
  useEdit(PLAN_ACTIONS.commits, ACTION_KINDS.write, "Choose who commits what the Builders of a waiting plan make: the Builders as they work, or the Coordinator on the same branches once it reviewed them. Null takes the choice off.", { commits: { type: ["string", "null"], enum: [...Object.values(COMMIT_POLICIES), null] } }, ["commits"], (args) => ({ op: "commits", commits: Object.values(COMMIT_POLICIES).find((who) => who === args.commits) ?? null }));
  useEdit(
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

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.agents,
        kind: ACTION_KINDS.read,
        description: "Read who each agent of a waiting plan would work as when it starts: its host, model, effort, character and skills, each with the line it comes from, and what stands in its way. Tell the person of each problem before a start; nothing is replaced by itself.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(), planKey: PLAN }, required: ["projectId", "planKey"], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const planKey = requiredTextArgument(args, "planKey");
        return { projectId, planKey, link: planPagePath(projectId, planKey), ...(await readPlanAgents(projectId, planKey)) };
      },
    }),
    [],
  );

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.work,
        kind: ACTION_KINDS.read,
        description: "Read who could work on what in a waiting plan: which open items can run at the same time and why the others cannot, how earlier items went with each model on this project, who the plan names now, the models to suggest from, how each agent stands for work (unknown: its sign-in cannot be read), what is already suggested, and asksFirst: the agents whose commands would be refused in the background until the person allows them in the file named. Tell them that before a start.",
        projectArgument: "projectId",
        arguments: { type: "object", properties: { projectId: projectIdField(), planKey: PLAN }, required: ["projectId", "planKey"], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const planKey = requiredTextArgument(args, "planKey");
        const [{ plan }, { work }] = await Promise.all([readPlan(projectId, planKey), readPlanWork(projectId, planKey)]);
        const { planKey: key, plan: name, link, items, team } = toldOf(projectId, plan);
        return { projectId, planKey: key, plan: name, link, team, items: items.map((item, index) => ({ number: item.number, id: item.id, title: item.title, what: item.what, verify: item.verify, builder: plan.items[index]?.builder ?? null })), ...work, models: offeredOf(offered), agents: agents.map((agent) => ({ host: agent.host, name: agent.title, standing: standingOf(agent) })) };
      },
    }),
    [offeredKey, agents.map((agent) => standingOf(agent)).join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.suggest,
        kind: ACTION_KINDS.preference,
        description: "Show the person a suggestion on items of a waiting plan: a model to build each, from how hard it is and how it can be checked, and the files it will likely touch. Read plan.work first. It changes nothing in the plan; the person takes each, changes it or lets it go. Leave the seat out when there is not enough to tell, and say what is missing. A lighter model than the plan's own is suggested only with the reason said.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            planKey: PLAN,
            items: {
              type: "array",
              minItems: 1,
              items: {
                type: "object",
                properties: {
                  item: ITEM,
                  seat: { type: ["string", "null"], description: "`host model <model>` from what plan.work lists, with ` effort <level>` from its efforts when it has some. Null: not enough to tell." },
                  why: { type: "string", description: "One plain sentence for the person, in their language." },
                  files: { type: "array", items: { type: "string" }, description: "Paths in the project it will likely touch; a folder ends with /." },
                },
                required: ["item", "why"],
                additionalProperties: false,
              },
            },
          },
          required: ["projectId", "planKey", "items"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const items = (Array.isArray(args.items) ? args.items.filter(isRecord) : []).map((each) => {
          const asked = typeof each.seat === "string" && each.seat.trim() !== "" ? seatGiven(each.seat) : null;
          const seat = asked === null ? null : seatOffered(offered, asked);
          if (asked !== null && seat === null) throw new Error(`${textArgument(each.seat)} is not offered: ${whatIsOffered(offered, asked)}`);
          return { item: refOf(each.item), seat, why: textArgument(each.why), files: each.files === undefined ? [] : textListArgument(each.files, "files") };
        });
        return changeWork(args, { op: "suggest", items });
      },
    }),
    [client, offeredKey],
  );

  const SOME = { type: "array", items: { type: "string" }, description: "The items' ids; left out, every suggestion of the plan." } as const;
  const onSuggestions = (args: Readonly<Record<string, unknown>>, op: "accept" | "ignore") => changeWork(args, { op, ...(args.items === undefined ? {} : { items: textListArgument(args.items, "items") }) });
  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.accept,
        kind: ACTION_KINDS.write,
        description: "Take suggestions into a waiting plan: each item then names who builds it and the files it touches. Only when the person says so.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: projectIdField(), planKey: PLAN, items: SOME }, required: ["projectId", "planKey"], additionalProperties: false },
      },
      run: (args) => onSuggestions(args, "accept"),
    }),
    [client],
  );
  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.ignore,
        kind: ACTION_KINDS.preference,
        description: "Let suggestions on a waiting plan go; the plan stays as it is.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: projectIdField(), planKey: PLAN, items: SOME }, required: ["projectId", "planKey"], additionalProperties: false },
      },
      run: (args) => onSuggestions(args, "ignore"),
    }),
    [client],
  );

  const assign = async (args: Readonly<Record<string, unknown>>) => {
    const projectId = requiredTextArgument(args, "projectId");
    const planKey = requiredTextArgument(args, "planKey");
    const named = refOf(args.item);
    const item = itemIn((await readPlan(projectId, planKey)).plan, named);
    // An item still without an id gets one the way Start gives it; its place in the list finds it again.
    const itemId = item.id ?? itemIn((await assignItemIds(projectId, planKey)).plan, item.number).id;
    if (itemId === null) throw new Error(`the item ${String(named)} got no id of its own`);
    const { placed, noted } = placing();
    const { plan: assigned } = await assignItem(projectId, planKey, itemId, await rolesGiven(args, item, placed));
    await changed(projectId, planKey);
    return noted(changedIn(projectId, assigned, itemId));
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
