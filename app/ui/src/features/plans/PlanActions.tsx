import { ACTION_KINDS, NO_ARGUMENTS, type ActionKind } from "@contracts/catalog";
import { ERROR_CODES } from "@contracts/api";
import type { Plan, PlanEdit, PlanBuilders, PlanItemParts, PlanItemRef, PlanWorkChange, ShiftChecks, ShiftQuestions, Seat } from "@contracts/plans";
import { ASK_TIMEOUTS, CHECK_TIMES } from "@contracts/plans";
import { EFFORT_SUPPORT } from "@contracts/agents";
import { MODEL_ROLES } from "@contracts/settings";
import { QUERY_KEYS } from "@core/constants";
import { ApiError } from "@shared/api/client";
import { isRecord, projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { standingOf, useAgents, useCanWork, useModelChoices } from "@shared/agents/use-agents";
import { nearestOffered, type Offered, offeredOf, seatOffered } from "@shared/agents/offered-models";
import { assignItem, assignItemIds, changePlanWork, choiceOfSeat, createPlan, editPlan, readPlan, readPlanWork, seatOfChoice } from "./api";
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
  shift: "plan.set-shift",
  assign: "plan.assign",
  work: "plan.work",
  suggest: "plan.suggest",
  accept: "plan.accept-suggestions",
  ignore: "plan.ignore-suggestions",
  team: "plan.set-team",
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

const namedAs = (projectId: string, plan: Plan) => ({ projectId, planKey: plan.key, plan: plan.name, link: planPagePath(projectId, plan.key) });

const itemTold = ({ number, id, title, state, what, verify, evidence, commit, revision, builder, review, fallback }: Plan["items"][number]) => ({ number, id, title, state, what, verify, evidence, commit, revision, builder, review, fallback });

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
});

/** What an agent is told after a change: the item that changed, the others by name, and what the plan lacks now. An agent puts a long answer aside in a file. */
const changedIn = (projectId: string, plan: Plan, itemId: string | null) => {
  const changed = plan.items.find((item) => itemId !== null && item.id === itemId);
  return { ...namedAs(projectId, plan), ...(changed === undefined ? {} : { changed: itemTold(changed) }), items: plan.items.map(({ number, id, title }) => ({ number, id, title })), gates: plan.gates, lacks: plan.lacks, shift: shiftTold(plan.shift), team: plan.team };
};

const refOf = (value: unknown): PlanItemRef => {
  if (typeof value === "number" || (typeof value === "string" && value !== "")) return value;
  throw new Error("item must be an item's id or its place");
};

const PART_NAMES = ["title", "what", "verify", "evidence", "commit"] as const;

const partsOf = (args: Readonly<Record<string, unknown>>): PlanItemParts => Object.fromEntries(PART_NAMES.filter((name) => args[name] !== undefined).map((name) => [name, textArgument(args[name])]));

const revisionOf = (args: Readonly<Record<string, unknown>>) => (args.revision === undefined ? {} : { revision: textArgument(args.revision) });

const SEAT_FORM = "host model <model> effort <level>, such as cursor model grok-4.7 effort high";
const SEAT_WORDS = /^\S+(?: model \S+)?(?: effort \S+)?$/;

/** A seat as its words or its parts name it; null for none. */
const seatGiven = (value: unknown): Seat | null => {
  if (typeof value === "string" && value.trim() !== "") {
    if (!SEAT_WORDS.test(value.trim())) throw new Error(`${value} cannot be read; write it as: ${SEAT_FORM}`);
    return seatOfChoice(value);
  }
  return isRecord(value) && typeof value.host === "string" ? (value as unknown as Seat) : null;
};

/** What can be asked for instead of a seat nobody offers. */
const whatIsOffered = (offered: Offered, asked: Seat): string =>
  offered[asked.host] === undefined ? `the agents that can work are ${Object.keys(offered).join(", ")}` : `${asked.host} offers ${JSON.stringify(nearestOffered(offered, asked))}`;

/** The seat an item has already that `asked` means: one named with no effort keeps the effort it had, also when its agent lists it no more. */
const seatKept = (asked: Seat, has: readonly (Seat | null | undefined)[]): Seat | null =>
  asked.effort === undefined ? (has.find((each) => choiceOfSeat(each) === choiceOfSeat(asked)) ?? null) : null;

const buildersGiven = (value: unknown, placed: (seat: Seat | null) => Seat | null): PlanBuilders | null => {
  if (!isRecord(value)) return null;
  const seats = Array.isArray(value.seats) ? value.seats.filter(isRecord) : [];
  return { atOnce: Number(value.atOnce), seats: seats.flatMap((each) => { const seat = placed(seatGiven(each.seat)); return seat === null ? [] : [{ count: Number(each.count), seat }]; }) };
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
  const listedKey = JSON.stringify(offeredOf(listed));
  const offeredKey = JSON.stringify(offeredOf(offered));
  /** A seat as its agent's command line takes it. An agent that lists no models is taken at its word. */
  const placed = (seat: Seat | null): Seat | null => {
    if (seat === null) return null;
    const found = seatOffered(listed, seat);
    if (found === null && (listed[seat.host]?.models.length ?? 0) > 0) throw new Error(`${seat.host} does not offer ${[seat.model, seat.effort].filter(Boolean).join(" at ")}; it offers ${JSON.stringify(nearestOffered(listed, seat))}`);
    return found ?? seat;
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
            return changedIn(projectId, plan, itemId);
          } catch (error) {
            throw explained(error);
          } finally {
            await changed(projectId, planKey);
          }
        },
      }),
      [client, listedKey],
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

  useEdit(PLAN_ACTIONS.shift, ACTION_KINDS.write, "Set how a waiting plan's shift works: when its checks run, what happens to a question only the person can answer, and how long it may last. One left out stays. It reaches that shift alone; say its effect in a line.", {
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
  }, [], (args) => ({
    op: "shift",
    ...(isRecord(args.checks) ? { checks: args.checks as unknown as ShiftChecks } : {}),
    ...(isRecord(args.questions) ? { questions: args.questions as unknown as ShiftQuestions } : {}),
    ...(args.hours === undefined ? {} : { hours: Number(args.hours) }),
  }));

  useEdit(PLAN_ACTIONS.team, ACTION_KINDS.write, "Set who works a waiting plan's shift: the agent that coordinates it, how many Builders may work at once, and which models the Builders are. One left out stays, and null takes it off the plan. Only as the person asked; say it back in a line.", {
    coordinator: { type: ["string", "null"], description: SEAT_FORM },
    builders: {
      type: ["object", "null"],
      properties: {
        atOnce: { type: "integer", minimum: 0, description: "The most that work at the same time; 0 for none." },
        seats: { type: "array", items: { type: "object", properties: { count: { type: "integer", minimum: 1 }, seat: { type: "string", description: SEAT_FORM } }, required: ["count", "seat"], additionalProperties: false }, description: "The models they are; none leaves it to the Coordinator." },
      },
      required: ["atOnce"],
      additionalProperties: false,
    },
  }, [], (args) => ({
    op: "team",
    ...(args.coordinator === undefined ? {} : { coordinator: placed(seatGiven(args.coordinator)) }),
    ...(args.builders === undefined ? {} : { builders: buildersGiven(args.builders, placed) }),
  }));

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
          const asked = seatGiven(each.seat);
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
    const find = (plan: Plan) => plan.items.find((item) => item.id === named || item.number === Number(named));
    const { plan } = await readPlan(projectId, planKey);
    // An item still without an id gets one the way Start gives it; its place in the list finds it again.
    const itemId = find(plan)?.id ?? find((await assignItemIds(projectId, planKey)).plan)?.id ?? null;
    if (itemId === null) throw new Error(`the plan has no item ${String(named)}`);
    const item = find(plan);
    const seat = (value: unknown, has: readonly (Seat | null | undefined)[]): Seat | null => {
      const asked = seatGiven(value);
      return asked === null ? null : (seatKept(asked, has) ?? placed(asked));
    };
    const takesOver = (value: unknown): readonly Seat[] => textArgument(value).split(";").map((part) => seat(part.trim(), item?.fallback ?? [])).filter((each) => each !== null);
    const { plan: assigned } = await assignItem(projectId, planKey, itemId, {
      ...(args.builder === undefined ? {} : { builder: seat(args.builder, [item?.builder]) }),
      ...(args.review === undefined ? {} : { review: args.review === NO_REVIEW ? NO_REVIEW : seat(args.review, [item?.review === NO_REVIEW ? null : item?.review]) }),
      ...(args.fallback === undefined ? {} : { fallback: takesOver(args.fallback) }),
    });
    await changed(projectId, planKey);
    return changedIn(projectId, assigned, itemId);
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
            builder: { type: "string", description: `${SEAT_FORM}; or a host alone, or empty to use the project default.` },
            review: { type: "string", description: "Written as builder is, or `none`, or empty to use the default." },
            fallback: { type: "string", description: "What takes over, in order: each written as builder is, separated by `;`; or empty." },
          },
          required: ["projectId", "planKey", "item"],
          additionalProperties: false,
        },
      },
      run: assign,
    }),
    [client, listedKey],
  );

  return null;
};
