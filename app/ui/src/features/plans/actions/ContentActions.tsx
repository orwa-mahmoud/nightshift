import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { SkillRef } from "@contracts/skills";
import { isRecord, nullableTextArgument, projectIdField, requiredTextArgument, textArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { ITEM, refOf, REVISION, PARTS, partsOf, revisionOf } from "@shared/items/arguments";
import { useQueryClient } from "@tanstack/react-query";
import { createPlan, readPlan } from "../api";
import { PLAN_ACTIONS } from "../action-keys";
import { PLAN } from "./plan-arguments";
import { toldOf } from "./told";
import { usePlanChanged, usePlanEdit } from "./use-plan-edits";

/** The skills an argument names, each by its source and its key; none when it is left out. */
const skillsArgument = (value: unknown): readonly SkillRef[] => {
  if (value === undefined) return [];
  if (!Array.isArray(value) || !value.every(isRecord)) throw new Error("skills must be a list, each with its source and key");
  return value.map((skill) => ({ source: requiredTextArgument(skill, "source"), key: requiredTextArgument(skill, "key") }));
};

/** Starting and reading a plan, and changing its items, its gates and its contract. */
export const ContentActions = () => {
  const client = useQueryClient();
  const changed = usePlanChanged();

  useAction(
    () => ({
      descriptor: {
        key: PLAN_ACTIONS.create,
        kind: ACTION_KINDS.write,
        description: "Start a new plan with a name and no items yet, on a plan contract, a plan item template and a profile from the catalogs; each left out is the one in use.",
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: projectIdField(),
            name: { type: "string", description: "What the plan is about, in a few words." },
            contract: { type: "string", description: "The key of the plan contract it takes, from the plan-contracts catalog." },
            itemTemplate: { type: "string", description: "The key of the plan item template its items take, from the plan-items catalog." },
            profile: { type: "string", description: "The key of the profile its shift works on, from the profiles catalog." },
            skills: { type: "array", items: { type: "object", properties: { source: { type: "string" }, key: { type: "string" } }, required: ["source", "key"], additionalProperties: false }, description: "The skills its shift's Coordinator works with." },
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
        const skills = skillsArgument(args.skills);
        const { plan } = await createPlan(projectId, {
          name: requiredTextArgument(args, "name").trim(),
          ...(contract === null ? {} : { contract }),
          ...(itemTemplate === null ? {} : { itemTemplate }),
          ...(profile === null ? {} : { profile }),
          ...(skills.length === 0 ? {} : { skills }),
        });
        await changed(projectId);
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

  usePlanEdit(PLAN_ACTIONS.add, ACTION_KINDS.write, "Add an item to a waiting plan, last or at a place.", { title: { type: "string", description: "What it is, in a few words." }, ...PARTS, place: { type: "integer", minimum: 1, description: "Its place from 1; left out, last." } }, ["title"], (args) => ({
    ...partsOf(args),
    op: "add",
    title: requiredTextArgument(args, "title"),
    ...(args.place === undefined ? {} : { place: Number(args.place) }),
  }));
  usePlanEdit(PLAN_ACTIONS.change, ACTION_KINDS.write, "Change an item of a waiting plan: only the parts named. A part left out stays, an empty one is taken off.", { item: ITEM, title: { type: "string", description: "Its new title." }, ...PARTS, revision: REVISION }, ["item"], (args) => ({
    ...partsOf(args),
    ...revisionOf(args),
    op: "change",
    item: refOf(args.item),
  }));
  usePlanEdit(PLAN_ACTIONS.move, ACTION_KINDS.write, "Move an item of a waiting plan to another place. What other items wait for follows it.", { item: ITEM, place: { type: "integer", minimum: 1, description: "Its new place, from 1." } }, ["item", "place"], (args) => ({ op: "move", item: refOf(args.item), place: Number(args.place) }));
  usePlanEdit(PLAN_ACTIONS.remove, ACTION_KINDS.destructive, "Take an item out of a waiting plan, with everything it says.", { item: ITEM, revision: REVISION }, ["item"], (args) => ({ ...revisionOf(args), op: "remove", item: refOf(args.item) }));
  usePlanEdit(PLAN_ACTIONS.gates, ACTION_KINDS.write, "Set what a waiting plan's gates check: the commands they run, in place of the ones they list, or with text the gates as they are written.", { commands: { type: "array", items: { type: "string" }, description: "Every command, each as it is typed; none for no gate." }, text: { type: "string", description: "The whole gates in place of commands, as Markdown: each command between backticks, plain words, or `- <repository>:` before a command for one repository. Empty for none." }, revision: REVISION }, [], (args) => ({ ...revisionOf(args), op: "gates", ...(args.text === undefined ? { commands: textListArgument(args.commands, "commands") } : { text: textArgument(args.text) }) }));
  usePlanEdit(PLAN_ACTIONS.section, ACTION_KINDS.write, "Write one section of a waiting plan's contract, the rules every item follows; one that is not there is added, and an empty text takes it out.", { heading: { type: "string", description: "The section's heading, without its marks." }, text: { type: "string", description: "The whole text under it, as Markdown." }, to: { type: "string", description: "Another heading for the same section; left out, it keeps its own." }, revision: REVISION }, ["heading", "text"], (args) => ({
    ...revisionOf(args),
    op: "section",
    heading: requiredTextArgument(args, "heading"),
    text: textArgument(args.text),
    ...(args.to === undefined ? {} : { to: requiredTextArgument(args, "to") }),
  }));
  usePlanEdit(PLAN_ACTIONS.opening, ACTION_KINDS.write, "Write the opening of a waiting plan's contract: the words under its title and above its first section.", { text: { type: "string", description: "The whole opening, as Markdown; empty for none." }, revision: REVISION }, ["text"], (args) => ({ ...revisionOf(args), op: "opening", text: textArgument(args.text) }));
  usePlanEdit(PLAN_ACTIONS.moveSection, ACTION_KINDS.write, "Move a section of a waiting plan's contract to another place among its sections.", { heading: { type: "string", description: "The section's heading." }, place: { type: "integer", minimum: 1, description: "Its new place, from 1." }, revision: REVISION }, ["heading", "place"], (args) => ({ ...revisionOf(args), op: "move-section", heading: requiredTextArgument(args, "heading"), place: Number(args.place) }));
  usePlanEdit(PLAN_ACTIONS.removeSection, ACTION_KINDS.destructive, "Delete a section of a waiting plan's contract, with everything under its heading.", { heading: { type: "string", description: "The section's heading." }, revision: REVISION }, ["heading"], (args) => ({ ...revisionOf(args), op: "remove-section", heading: requiredTextArgument(args, "heading") }));

  return null;
};
