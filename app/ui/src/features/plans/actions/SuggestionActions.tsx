import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { PlanWorkChange, Seat } from "@contracts/plans";
import { EFFORT_SUPPORT } from "@contracts/agents";
import { MODEL_ROLES } from "@contracts/settings";
import { isRecord, projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { standingOf, useAgents, useCanWork, useModelChoices } from "@shared/agents/use-agents";
import { nearestOffered, type Offered, offeredOf, seatOffered } from "@shared/agents/offered-models";
import { ITEM, refOf } from "@shared/items/arguments";
import { choiceOfSeat } from "@shared/agents/seat-choice";
import { changePlanWork, readPlan, readPlanAgents, readPlanWork } from "../api";
import { PLAN_ACTIONS } from "../action-keys";
import { planPagePath } from "../paths";
import { seatGiven } from "@shared/team/assignment-arguments";
import { PLAN } from "./plan-arguments";
import type { Arguments } from "@shared/team/role-arguments";
import { toldOf } from "./told";
import { usePlanChanged } from "./use-plan-edits";

/** What can be asked for instead of a seat nobody offers. */
const whatIsOffered = (offered: Offered, asked: Seat): string =>
  offered[asked.host] === undefined ? `the agents that can work are ${Object.keys(offered).join(", ")}` : `${asked.host} offers ${JSON.stringify(nearestOffered(offered, asked))}`;

/** Who could work on what in a plan, and the suggestions a person takes or lets go. */
export const SuggestionActions = () => {
  const client = useQueryClient();
  const changed = usePlanChanged();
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

  const changeWork = async (args: Arguments, change: PlanWorkChange) => {
    const projectId = requiredTextArgument(args, "projectId");
    const planKey = requiredTextArgument(args, "planKey");
    try {
      const { work } = await changePlanWork(projectId, planKey, change);
      return { projectId, planKey, link: planPagePath(projectId, planKey), order: work.order, suggestions: work.suggestions };
    } finally {
      await changed(projectId);
    }
  };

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
  const onSuggestions = (args: Arguments, op: "accept" | "ignore") => changeWork(args, { op, ...(args.items === undefined ? {} : { items: textListArgument(args.items, "items") }) });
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

  return null;
};
