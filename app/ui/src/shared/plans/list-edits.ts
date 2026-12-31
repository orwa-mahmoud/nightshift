import { ACTION_KINDS, type ActionKind } from "@contracts/catalog";
import { type PlanEdit, type ReviewAssignment, COMMIT_POLICIES, PLAN_PLACES, REVIEW_CHOICES } from "@contracts/plans";
import { isRecord, requiredTextArgument, textArgument, textListArgument } from "../catalog/arguments";
import { ITEM, refOf, REVISION, revisionOf } from "../items/arguments";
import { ASSIGNMENT_SCHEMA, assignmentGiven } from "../team/assignment-arguments";
import type { ListAgents } from "../team/context";
import { reviewerSaid } from "../team/lines";
import { type Arguments, type Placed, ROLE_ARGUMENTS, rolesGiven } from "../team/role-arguments";
import type { ListActions } from "./edited-list";

/** An edit of what stands above the items of a list: its contract, its gates and its agents. */
type ListEdit = Extract<PlanEdit, { op: "opening" | "section" | "move-section" | "remove-section" | "gates" | "team" | "roles" | "agent" | "at-once" | "commits" }>;

/** One action that makes such an edit, on whichever list its other arguments name. */
export interface ListEditAction {
  readonly key: string;
  readonly kind: ActionKind;
  readonly description: string;
  readonly properties: Arguments;
  readonly required: readonly string[];
  /** The edit a call asks for; `read` gives what the list says now, and `placed` writes a seat as its agent takes it. */
  readonly editOf: (args: Arguments, read: () => Promise<Pick<ListAgents, "team" | "roles">>, placed: Placed) => ListEdit | Promise<ListEdit>;
}

const HEADING = { type: "string", description: "The section's heading, without its marks." } as const;
const SECTION_PLACE = { type: "integer", minimum: 1, description: "Its new place, from 1." } as const;

/** The actions that change the contract and the gates of a list; `of` names the list in a sentence. */
export const contractEdits = (actions: ListActions, of: string): readonly ListEditAction[] => [
  {
    key: actions.gates,
    kind: ACTION_KINDS.write,
    description: `Set what the gates of ${of} check: the commands they run, in place of the ones they list, or with text the gates as they are written.`,
    properties: { commands: { type: "array", items: { type: "string" }, description: "Every command, each as it is typed; none for no gate." }, text: { type: "string", description: "The whole gates in place of commands, as Markdown: each command between backticks, plain words, or `- <repository>:` before a command for one repository. Empty for none." }, revision: REVISION },
    required: [],
    editOf: (args) => ({ ...revisionOf(args), op: "gates", ...(args.text === undefined ? { commands: textListArgument(args.commands, "commands") } : { text: textArgument(args.text) }) }),
  },
  {
    key: actions.section,
    kind: ACTION_KINDS.write,
    description: `Write one section of the contract of ${of}, the rules every item follows; one that is not there is added, and an empty text takes it out.`,
    properties: { heading: HEADING, text: { type: "string", description: "The whole text under it, as Markdown." }, to: { type: "string", description: "Another heading for the same section; left out, it keeps its own." }, revision: REVISION },
    required: ["heading", "text"],
    editOf: (args) => ({ ...revisionOf(args), op: "section", heading: requiredTextArgument(args, "heading"), text: textArgument(args.text), ...(args.to === undefined ? {} : { to: requiredTextArgument(args, "to") }) }),
  },
  {
    key: actions.opening,
    kind: ACTION_KINDS.write,
    description: `Write the opening of the contract of ${of}: the words under its title and above its first section.`,
    properties: { text: { type: "string", description: "The whole opening, as Markdown; empty for none." }, revision: REVISION },
    required: ["text"],
    editOf: (args) => ({ ...revisionOf(args), op: "opening", text: textArgument(args.text) }),
  },
  {
    key: actions.moveSection,
    kind: ACTION_KINDS.write,
    description: `Move a section of the contract of ${of} to another place among its sections.`,
    properties: { heading: HEADING, place: SECTION_PLACE, revision: REVISION },
    required: ["heading", "place"],
    editOf: (args) => ({ ...revisionOf(args), op: "move-section", heading: requiredTextArgument(args, "heading"), place: Number(args.place) }),
  },
  {
    key: actions.removeSection,
    kind: ACTION_KINDS.destructive,
    description: `Delete a section of the contract of ${of}, with everything under its heading.`,
    properties: { heading: HEADING, revision: REVISION },
    required: ["heading"],
    editOf: (args) => ({ ...revisionOf(args), op: "remove-section", heading: requiredTextArgument(args, "heading") }),
  },
];

const BUILDERS = {
  type: ["object", "null"],
  properties: {
    atOnce: { type: "integer", minimum: 0, description: "The most that work at the same time; 0 for none." },
    seats: { type: "array", items: { type: "object", properties: { count: { type: "integer", minimum: 1 }, seat: ASSIGNMENT_SCHEMA }, required: ["count", "seat"], additionalProperties: false }, description: "Who they are; none leaves it to the Coordinator." },
  },
  required: ["atOnce"],
  additionalProperties: false,
} as const;

/**
 * The actions that choose who works a list. `reader` is the action that says who it names now, and
 * `perItem` whether one agent of an item can be written too, or only the lines for every item.
 */
export const teamEdits = (actions: ListActions, { of, reader, perItem }: Readonly<{ of: string; reader: string; perItem: boolean }>): readonly ListEditAction[] => [
  {
    key: actions.team,
    kind: ACTION_KINDS.write,
    description: `Set who works the shift of ${of}: its Coordinator, how many Builders may work at once, and who the Builders are. One left out stays, and null takes it off. Only as the person asked; say it back in a line.`,
    properties: { coordinator: ASSIGNMENT_SCHEMA, onlyDirects: { type: "boolean", description: "true: the Coordinator only directs its Builders and builds nothing itself. false: it works items too, beside them." }, builders: BUILDERS },
    required: [],
    editOf: async (args, read, placed) => {
      const { team } = args.coordinator === undefined && args.builders === undefined ? { team: null } : await read();
      const seats = isRecord(args.builders) && Array.isArray(args.builders.seats) ? args.builders.seats.filter(isRecord) : [];
      const entries = await Promise.all(seats.map(async (each) => ({ count: Number(each.count), seat: await assignmentGiven(each.seat, null, placed) })));
      return {
        op: "team",
        ...(args.onlyDirects === undefined ? {} : { onlyDirects: args.onlyDirects === true }),
        ...(args.coordinator === undefined ? {} : { coordinator: await assignmentGiven(args.coordinator, team?.coordinator ?? null, placed) }),
        ...(args.builders === undefined ? {} : { builders: isRecord(args.builders) ? { atOnce: Number(args.builders.atOnce), seats: entries.flatMap(({ count, seat }) => (seat === null ? [] : [{ count, seat }])) } : null }),
      };
    },
  },
  {
    key: actions.roles,
    kind: ACTION_KINDS.write,
    description: `Set who builds, who reviews and what takes over every item of ${of} that names nobody. One left out stays.`,
    properties: ROLE_ARGUMENTS,
    required: [],
    editOf: async (args, read, placed) => ({ ...(await rolesGiven(args, (await read()).roles, placed)), op: "roles" }),
  },
  {
    key: actions.agent,
    kind: ACTION_KINDS.write,
    description: perItem
      ? `Write one agent of ${of}, and leave every other one as it is: a Judge, a candidate's Builder, a fallback, one of the shift's Builders, or who coordinates, builds or reviews.`
      : `Write one agent of ${of}, and leave every other one as it is: one of its Builders, a fallback, or who coordinates it, or builds or reviews every item that names nobody.`,
    properties: {
      at: { type: "string", enum: perItem ? Object.values(PLAN_PLACES) : [PLAN_PLACES.coordinator, PLAN_PLACES.anyBuilder, PLAN_PLACES.builder, PLAN_PLACES.reviewer, PLAN_PLACES.fallback], description: "Which line it is on." },
      ...(perItem ? { item: { ...ITEM, type: ["string", "number", "null"], description: "The item, by its id or place; left out for the plan's own line for every item." } } : {}),
      entry: { type: ["integer", "null"], minimum: 1, description: "Which one of a list, from 1; left out adds one at the end." },
      was: { type: ["string", "object", "null"], description: `What ${reader} says there now, whole. Given, a change somebody made since is not written over.` },
      to: { ...ASSIGNMENT_SCHEMA, description: "An agent, its model and effort, or a character, as the team's Coordinator is said; null takes it off." },
      count: { type: "integer", minimum: 1, description: "For any-builder: how many work as it." },
    },
    required: ["at", "to"],
    editOf: async (args, _read, placed) => {
      const at = Object.values(PLAN_PLACES).find((place) => place === args.at);
      if (at === undefined) throw new Error("at must be one of the places it lists");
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
    },
  },
  {
    key: actions.atOnce,
    kind: ACTION_KINDS.write,
    description: `Set how many Builders of ${of} may work at the same time; the named ones stay. 0 is no Builders, and null leaves it to the contract: both take the named ones out.`,
    properties: { atOnce: { type: ["integer", "null"], minimum: 0 } },
    required: ["atOnce"],
    editOf: (args) => ({ op: "at-once", atOnce: args.atOnce === null ? null : Number(args.atOnce) }),
  },
  {
    key: actions.commits,
    kind: ACTION_KINDS.write,
    description: `Choose who commits what the Builders of ${of} make: the Builders as they work, or the Coordinator on the same branches once it reviewed them. Null takes the choice off.`,
    properties: { commits: { type: ["string", "null"], enum: [...Object.values(COMMIT_POLICIES), null] } },
    required: ["commits"],
    editOf: (args) => ({ op: "commits", commits: Object.values(COMMIT_POLICIES).find((who) => who === args.commits) ?? null }),
  },
];
