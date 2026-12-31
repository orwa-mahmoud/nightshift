import type { CatalogFact } from "./catalogs.js";
import type { ItemState } from "./punch-list.js";
import type { AgentRole } from "./shifts.js";
import type { SkillRef } from "./skills.js";
import type { Strategy } from "./timeline.js";

export { ITEM_STATES, type ItemState } from "./punch-list.js";

/** A host, and the connection, model and effort a shift reads after it. */
export interface Seat {
  readonly host: string;
  /** The connection of the host, such as a second account; left out for the host's default one. */
  readonly connection?: string;
  readonly model?: string;
  readonly effort?: string;
}

/** A character a plan names: by its id, with its name when it was chosen. Nothing else of it reaches a plan. */
export interface NamedCharacter {
  readonly id: string;
  readonly name: string;
}

/** What a plan says instead of a character: the agent acts as none, whatever a wider line names. */
export const NO_CHARACTER = "none";

/** One skill switched on or off for one assignment, over what the character has. */
export interface SkillSwitch extends SkillRef {
  readonly on: boolean;
}

/**
 * What one line of a plan says about its agent. Each part may be left out, for a wider line, the
 * project or the character itself to say. It holds references only, never a character's
 * instructions or a skill's text.
 */
export interface Assignment {
  readonly host?: string;
  /** The connection of the host, such as a second account; left out for the host's default one. */
  readonly connection?: string;
  readonly model?: string;
  readonly effort?: string;
  readonly character?: NamedCharacter | typeof NO_CHARACTER;
  readonly skills?: readonly SkillSwitch[];
  /** The line's or entry's words when nobody can read them, and then nothing else is here. Sent back as it is, it stays as it is written. */
  readonly unread?: UnreadWords;
}

/** Words of a plan nobody can read, as written, and why in an English sentence that names the word at fault. */
export interface UnreadWords {
  readonly words: string;
  readonly why: string;
}

/** What a review line can say instead of an agent: nobody reviews. */
export const REVIEW_CHOICES = { none: "none" } as const;
export type ReviewAssignment = Assignment | typeof REVIEW_CHOICES.none;
/** Who a review line names, in order; empty where no line says. */
export type ReviewersSaid = readonly Assignment[] | typeof REVIEW_CHOICES.none;

/** How several Reviewers come to one answer, by the key the core gives each way. */
export const AGREEMENTS = { coordinator: "coordinator", majority: "majority", everyone: "everyone" } as const;
export type Agreement = (typeof AGREEMENTS)[keyof typeof AGREEMENTS];

/** The most rounds of review: past `soft` the Reviewer is asked to wrap up, past `hard` no review starts; null where one is not set. */
export interface ReviewLimits {
  readonly soft: number | null;
  readonly hard: number | null;
}

/** Who builds, who reviews and what takes over, as a plan's lines name them; null or empty where they name none. */
export interface PlanRoles {
  readonly builder: Assignment | null;
  readonly review: ReviewersSaid;
  /** How several Reviewers agree; words that name no way are given as they are written. */
  readonly reviewing: Agreement | { readonly unread: UnreadWords } | null;
  /** Null where no line limits the rounds; words that set no limit are given as they are written. */
  readonly reviewRounds: ReviewLimits | { readonly unread: UnreadWords } | null;
  /** What a Reviewer past the soft limit is told; null for the words Nightshift has. */
  readonly reviewMessage: string | null;
  readonly fallback: readonly Assignment[];
}

/** How many agents are assigned, by role. A Builder of a candidate is a Builder; a candidate is no agent. */
export type AssignedAgents = Readonly<Record<AgentRole, number>>;

/** One limit of a budget: working time in seconds and tokens, each null where it is not limited. */
export interface BudgetLimit {
  readonly seconds: number | null;
  readonly tokens: number | null;
}

/** An item's budget: past `soft` its agent is asked to wrap up, at `hard` the item stops. */
export interface BudgetLimits {
  readonly soft: BudgetLimit;
  readonly hard: BudgetLimit;
}

/** What shows an item: keys of the evidence catalog, and what is written beside them. */
export interface ItemEvidence {
  readonly kinds: readonly string[];
  readonly words: string;
}

export interface PlanItem {
  /** Null until Start, or a write that needs one, gives the item its id. */
  readonly id: string | null;
  /** The item's place in the list, from 1. */
  readonly number: number;
  /** Its own file, relative to the project; null where it has none, and undefined from a core that does not say. */
  readonly path?: string | null;
  readonly title: string;
  /** What the item says under its line, as Markdown, without its Worker, Review and Fallback lines. */
  readonly body: string;
  /** The same text by its parts, each null where the item has none: what to build, how it is checked, what shows it and how it is committed. */
  readonly what: string | null;
  readonly verify: string | null;
  /** What shows the work, as the item's Evidence line holds it: words, file names, and `kind: <key>` for a catalog kind. */
  readonly evidence: string | null;
  /** The same by its parts; null where the item has no Evidence line. */
  readonly shows: ItemEvidence | null;
  readonly commit: string | null;
  /** The files it touches, as paths with commas between them. */
  readonly touches: string | null;
  /** The most it may use, in the words of its line. */
  readonly budget: string | null;
  /** The same budget as numbers; null where no line sets one. */
  readonly limits: BudgetLimits | { readonly unread: UnreadWords } | null;
  /** The key of the receipt it is written up with, from the receipts catalog; null for the one in use. */
  readonly receipt: string | null;
  /** What the item is at; a change names the one it was read at. */
  readonly revision: string;
  readonly state: ItemState;
  /** The key of the priority its own line names, kept from the draft it came from; null when it names none. */
  readonly priority: string | null;
  readonly builder: Assignment | null;
  readonly review: ReviewersSaid;
  readonly reviewing: PlanRoles["reviewing"];
  readonly reviewRounds: PlanRoles["reviewRounds"];
  readonly reviewMessage: PlanRoles["reviewMessage"];
  readonly fallback: readonly Assignment[];
  /** The competition the item asks for; null for an ordinary item. */
  readonly competition: PlanCompetition | null;
  /** The repositories its own line narrows its work to; null for every one the project works in. */
  readonly repositories: readonly string[] | null;
  /** The agents it is assigned to while it is open; the Coordinator only when nobody else builds it. */
  readonly assigned: AssignedAgents;
}

/** Who judges a competition. With the person, the others give their word first and the person's choice stands. */
export interface CompetitionJudge {
  readonly person: boolean;
  readonly coordinator: boolean;
  readonly agents: readonly Assignment[];
}

/** The most candidates one item can have. */
export const CANDIDATES_MAX = 99;

/** What an item asks for when several candidates are to be made of it. */
export interface PlanCompetition {
  readonly count: number;
  /** `together`, `groups` or `sequential`. */
  readonly pace: string;
  /** With `groups`, how many work at the same time; null for another pace. */
  readonly groupSize: number | null;
  /** The pace as the item's own line writes it. */
  readonly paceWords: string;
  /** Who builds each candidate; null for the item's own Builder. */
  readonly candidates: readonly (Assignment | null)[];
  readonly judge: CompetitionJudge;
  /** How the Judges' ballots are counted; null when the item's line names none that can be read. */
  readonly strategy: Strategy | null;
  /** Why no winner can be found as the item says; null when one can. */
  readonly unworkable: { readonly kind: JudgingProblem; /** The line's own words when they name no way. */ readonly words: string | null } | null;
}

/** What keeps a competition from finding its winner: words that name no way, a vote without Judges, or one with the Coordinator among them. */
export const JUDGING_PROBLEMS = { unknown: "unknown", noJudges: "no-judges", coordinatorVotes: "coordinator-votes" } as const;
export type JudgingProblem = (typeof JUDGING_PROBLEMS)[keyof typeof JUDGING_PROBLEMS];

/** One waiting plan: its contract is what stands above its items, and its record is the attribution file. */
export interface Plan {
  readonly key: string;
  /** The plan's file, relative to the project. */
  readonly path: string | null;
  readonly name: string;
  /** When the plan was made, in UTC; for a plan that does not record it, the earliest date its files show. Null when no date can be read. */
  readonly created: string | null;
  /** When the plan's contract, its items or what stands beside them last changed, in UTC, as their files show. Null when no date can be read. */
  readonly updated: string | null;
  readonly contract: string;
  /** The commands the plan's gates name, each once. */
  readonly gates: readonly string[];
  /** The gates as they are written: commands, plain words, or a command for one repository. */
  readonly gatesText: PlanSection;
  /** The roles the contract names for every item; an item's own lines replace them for that item. */
  readonly roles: PlanRoles;
  readonly items: readonly PlanItem[];
  /** The agents its open work is assigned to. */
  readonly assigned: AssignedAgents;
  /** The repositories chosen for a project that holds several; none for any other. */
  readonly repositories: readonly string[];
  readonly record: string | null;
  /** The text under the contract's title and above its first section. Left out by a core that does not send it yet. */
  readonly opening?: PlanSection;
  /** The contract's sections under their headings. */
  readonly sections: readonly PlanSection[];
  /** What the plan lacks, the gravest first: a list to read, never a block on its start. */
  readonly lacks: readonly PlanLack[];
  /** The parts of an item on lines of their own that the plan item template in use lists, in its order; the item form offers these. */
  readonly itemFields: readonly ItemField[];
  /** How its shift would work; null when the plan's file could not be read whole. */
  readonly shift: PlanShift | null;
  readonly team: PlanTeam;
  /** The profile it was made from, copied whole; null when it named none. Left out by a core that does not send it yet. */
  readonly profile?: HeldProfile | null;
  /** True when the catalog profile has changed since this plan took its copy. The plan page opens the same Review. */
  readonly profileChanged?: boolean;
}

/** The profile a plan, a shift or the archive holds: the copy when it has one, else the catalog entry a plan made before the copy still reads. */
export interface HeldProfile {
  readonly key: string;
  readonly title: string;
  readonly facts: readonly CatalogFact[];
  /** True when the folder holds the copy. False for a plan made before the copy, which still reads the catalog. */
  readonly copied: boolean;
}

/** POST to change a waiting plan's profile: a catalog key to copy, null to follow the project, or facts of the copy. */
export type HeldProfileChange =
  | { readonly profile: string | null }
  | { readonly facts: readonly CatalogFact[] };

/** GET or POST `/plans/:planKey/profile`: the profile the plan holds, or null. */
export interface HeldProfileAnswer {
  readonly profile: HeldProfile | null;
}

/** How many Builders of one agent a plan asks for. */
export interface BuilderSeats {
  readonly count: number;
  readonly seat: Assignment;
}

/** How many Builders may work at once, 0 for none, and the agents they are; no agents leaves them to the Coordinator. */
export interface PlanBuilders {
  readonly atOnce: number;
  readonly seats: readonly BuilderSeats[];
}

/** Who works a plan's shift, as the plan's own lines say it; null where they do not. */
export interface PlanTeam {
  readonly coordinator: Assignment | null;
  /** Whether the Coordinator only directs its Builders, and builds nothing itself. */
  readonly onlyDirects: boolean;
  readonly builders: PlanBuilders | null;
  /** Who makes the commits on a Builder's branch. */
  readonly commits: ShiftChoice<CommitPolicy>;
}

/** Who commits what a Builder makes: the Builder as it works, or the Coordinator on that same branch once it was reviewed. */
export const COMMIT_POLICIES = { builders: "builders", coordinator: "coordinator" } as const;
export type CommitPolicy = (typeof COMMIT_POLICIES)[keyof typeof COMMIT_POLICIES];

/** Where a plan has an agent work. `anyBuilder` is one entry of the shift's own Builders, for whichever item it takes. */
export const PLAN_PLACES = { coordinator: "coordinator", anyBuilder: "any-builder", builder: "builder", reviewer: "reviewer", candidate: "candidate", judge: "judge", fallback: "fallback" } as const;
export type PlanPlace = (typeof PLAN_PLACES)[keyof typeof PLAN_PLACES];

/** Where one part of who works a place comes from: its own line, the item's Builder line, the plan's line for every item, the project's default, the character, or the agent the start is asked to run on. `coordinator` is what the Coordinator itself runs on, for an agent nobody names. */
export const ASSIGNMENT_ORIGINS = { command: "command", assignment: "assignment", builder: "builder", plan: "plan", project: "project", character: "character", coordinator: "coordinator" } as const;
export type AssignmentOrigin = (typeof ASSIGNMENT_ORIGINS)[keyof typeof ASSIGNMENT_ORIGINS];

export interface Chosen<T> {
  readonly value: T;
  readonly from: AssignmentOrigin;
}

/** What stands in the way of a place's agent, character and skills. Nothing takes the place of what is missing. */
export const ASSIGNMENT_PROBLEMS = {
  unknownCharacter: "unknown-character",
  retiredCharacter: "retired-character",
  /** Its agent cannot be given the character's text as it is. */
  untoldCharacter: "untold-character",
  missingSkill: "missing-skill",
  /** Its source offers the skill, and it cannot be read. */
  unreadableSkill: "unreadable-skill",
  /** Its agent's program is not on this computer. */
  notInstalled: "not-installed",
  /** Its agent has no Nightshift plugin that can run a shift. */
  noPlugin: "no-plugin",
  /** Its agent cannot be started for a shift as it is asked for. */
  noLaunch: "no-launch",
} as const;
export type AssignmentProblem = {
  /** The line that asks for what is missing; `character` for a skill the character has by itself. */
  readonly from: AssignmentOrigin;
} & (
  | { readonly kind: typeof ASSIGNMENT_PROBLEMS.unknownCharacter | typeof ASSIGNMENT_PROBLEMS.retiredCharacter | typeof ASSIGNMENT_PROBLEMS.untoldCharacter; readonly character: NamedCharacter }
  | { readonly kind: typeof ASSIGNMENT_PROBLEMS.missingSkill | typeof ASSIGNMENT_PROBLEMS.unreadableSkill; readonly skill: SkillRef }
  | { readonly kind: typeof ASSIGNMENT_PROBLEMS.notInstalled | typeof ASSIGNMENT_PROBLEMS.noPlugin | typeof ASSIGNMENT_PROBLEMS.noLaunch; readonly host: string; /** In English, for the log and an agent. */ readonly why: string }
);

/** Who would work one place in the end, each part with where it comes from; null leaves the part to the host, or the host to the Coordinator's own. */
export interface PlanAgent {
  readonly place: PlanPlace;
  /** Which entry, candidate, Judge or fallback, from 1; null for the others. */
  readonly number: number | null;
  /** How many agents work as it at once. */
  readonly count: number;
  /** The item's place in the list; null for the shift's own agents. */
  readonly item: number | null;
  readonly host: Chosen<string> | null;
  readonly connection: Chosen<string> | null;
  readonly model: Chosen<string> | null;
  readonly effort: Chosen<string> | null;
  readonly character: Chosen<NamedCharacter | typeof NO_CHARACTER> | null;
  /** The name the plan gives the character, when it has another now. */
  readonly renamedFrom: string | null;
  readonly skills: readonly (SkillRef & { readonly from: AssignmentOrigin })[];
  readonly problems: readonly AssignmentProblem[];
}

/** A line of the plan whose agent cannot be read: the item's, or the contract's when it names none. */
export interface MisreadLine {
  readonly item: number | null;
  /** The word the line opens with. */
  readonly line: string;
  /** Which entry of the line, from 1, numbered as the line's list is; null for a line that says one thing. */
  readonly entry: number | null;
  /** What it says, as written. */
  readonly words: string;
  /** Why, in an English sentence that names the word at fault. */
  readonly why: string;
}

/** The query parameters of {@link PLAN_PATHS.planAgents}: the agent a start is asked to run on, over the plan's own. */
export const PLAN_AGENTS_QUERY = { host: "host", connection: "connection", model: "model", effort: "effort" } as const;

/** Every agent the open work of a plan names, as each would work. */
export interface PlanAgentsResponse {
  readonly agents: readonly PlanAgent[];
  readonly misread: readonly MisreadLine[];
}

/** How an open item stands beside the others, by its place. */
export interface ItemBeside {
  readonly number: number;
  /** The open items it waits for. */
  readonly waitsFor: readonly number[];
  /** The files it names, or an agent expects it to touch. */
  readonly files: readonly string[];
  /** The open items that touch the same files. */
  readonly shares: readonly { readonly with: number; readonly files: readonly string[] }[];
}

/** A plan's open items by how they can be worked. */
export interface PlanOrder {
  readonly items: readonly ItemBeside[];
  /** Nothing in common and nothing to wait for: all at once. */
  readonly together: readonly number[];
  /** Each group touches the same files: one after the other. */
  readonly inTurn: readonly (readonly number[])[];
  readonly waiting: readonly number[];
  /** They name no file, so there is not enough to tell. */
  readonly unclear: readonly number[];
}

/** How the items one model built went on the project. */
export interface ModelHistory {
  readonly seat: Seat;
  readonly items: number;
  readonly done: number;
  readonly sentBack: number;
  /** The middle item's working time; null when none was measured. */
  readonly seconds: number | null;
  /** False when there are too few items to judge by. */
  readonly enough: boolean;
}

/** What an agent suggested for one item; it reaches the plan only when it is taken. */
export interface WorkSuggestion {
  readonly item: string;
  readonly number: number | null;
  /** Null when there was not enough to tell. */
  readonly seat: Seat | null;
  readonly why: string;
  readonly files: readonly string[];
}

/** Who could work on what in a plan. */
export interface PlanWork {
  readonly order: PlanOrder;
  readonly history: readonly ModelHistory[];
  readonly suggestions: readonly WorkSuggestion[];
  /** The agents set to ask before they run a command, each with the settings file that says so. In the background nobody can answer, so an agent's commands are refused. */
  readonly asksFirst: readonly { readonly host: string; readonly file: string }[];
}

/** A change to what is suggested: new suggestions, or some taken into the plan or let go; with no items named, all. */
export type PlanWorkChange =
  | { readonly op: "suggest"; readonly items: readonly { readonly item: PlanItemRef; readonly seat?: Seat | null; readonly why: string; readonly files?: readonly string[] }[] }
  | { readonly op: "accept" | "ignore"; readonly items?: readonly string[] };

export interface PlanWorkResponse {
  readonly work: PlanWork;
}

/** When a shift's checks, the commands its gates name, run. All but `never` also run them at the end. */
export const CHECK_TIMES = { never: "never", end: "end", item: "item", items: "items", minutes: "minutes" } as const;
export interface ShiftChecks {
  readonly kind: (typeof CHECK_TIMES)[keyof typeof CHECK_TIMES];
  /** For `items` and `minutes`, how many. */
  readonly count: number | null;
}

/** What happens to a question only the owner can answer: its default ships, or the shift asks, waits, and then does as `onTimeout` says. */
export interface ShiftQuestions {
  readonly ask: boolean;
  readonly minutes: number | null;
  readonly onTimeout: AskTimeout;
}

/** Where a choice comes from: the plan's own lines, the project's rules, the default every shift starts with, or the profile in force. */
export const SHIFT_CHOICE_SOURCES = ["plan", "project", "built-in", "profile"] as const;
export interface ShiftChoice<T> {
  readonly value: T;
  readonly source: (typeof SHIFT_CHOICE_SOURCES)[number];
}

/** How a plan's shift works: written on the plan, and in that shift's own rules once it starts. */
export interface PlanShift {
  /** Null when the project leaves the cadence to words of the plan's own. */
  readonly checks: ShiftChoice<ShiftChecks | null>;
  readonly questions: ShiftChoice<ShiftQuestions>;
  /** Whole hours the shift may last; 0 is no limit. */
  readonly hours: ShiftChoice<number>;
  /** Whether the agent commits its work; how many commits is its to decide unless the contract says. */
  readonly commit: ShiftChoice<boolean>;
  /** Whether the agent pushes what it commits. */
  readonly push: ShiftChoice<boolean>;
  /** Whether the agent fixes every bug it finds on the way; without it, one outside its own work is only written in the snag log. */
  readonly bugs: ShiftChoice<boolean>;
}

export interface PlanSection {
  readonly heading: string;
  readonly text: string;
  /** What the section is at; a change names the one it was read at. */
  readonly revision: string;
}

/** What can lack: what shows the items, a gate, and an item that waits for one that is not there or comes after it. */
export const PLAN_LACKS = { evidence: "evidence", gates: "gates", missing: "missing", later: "later" } as const;
export interface PlanLack {
  readonly kind: (typeof PLAN_LACKS)[keyof typeof PLAN_LACKS];
  /** The items it is about, by place; none for the gates. */
  readonly items: readonly number[];
  /** The number of the item that is waited for. */
  readonly waitsFor?: number;
}

/** The parts of an item a line of its own holds, as the item form writes them. */
export const ITEM_FIELDS = ["verify", "evidence", "commit", "touches", "budget"] as const;
export type ItemField = (typeof ITEM_FIELDS)[number];

/** An item's parts as an edit writes them: one left out stays, an empty one is taken off. */
export interface PlanItemParts {
  readonly title?: string;
  readonly what?: string;
  readonly verify?: string;
  readonly evidence?: string;
  /** The same by its parts, in place of `evidence`; null takes the line off. */
  readonly shows?: ItemEvidence | null;
  readonly commit?: string;
  /** The files it touches, as paths with commas between them. */
  readonly touches?: string;
  /** The most it may use, as `soft 30m, hard 45m / 2M tokens`. */
  readonly budget?: string;
  /** The same as numbers, in place of `budget`; null takes the line off. */
  readonly limits?: BudgetLimits | null;
  /** A key of the receipts catalog; empty for the receipt in use. */
  readonly receipt?: string;
  /** A key of the priorities catalog; empty for none. */
  readonly priority?: string;
}

/** An item by its id, or by its place in the list while it has none. */
export type PlanItemRef = string | number;

/** One edit to a waiting plan. With `revision`, it is refused when the part changed since it was read. */
export type PlanEdit =
  | ({ readonly op: "add"; readonly title: string; readonly place?: number } & PlanItemParts)
  | ({ readonly op: "change"; readonly item: PlanItemRef; readonly revision?: string } & PlanItemParts)
  | { readonly op: "move"; readonly item: PlanItemRef; readonly place: number }
  | { readonly op: "remove"; readonly item: PlanItemRef; readonly revision?: string }
  /** The commands the gates run in place of those they list, or with `text` the gates as they are written. */
  | ({ readonly op: "gates"; readonly revision?: string } & ({ readonly commands: readonly string[] } | { readonly text: string }))
  | { readonly op: "section"; readonly heading: string; readonly text: string; readonly revision?: string; /** Another heading for the same section. */ readonly to?: string }
  | { readonly op: "opening"; readonly text: string; readonly revision?: string }
  | { readonly op: "move-section"; readonly heading: string; readonly place: number; readonly revision?: string }
  | { readonly op: "remove-section"; readonly heading: string; readonly revision?: string }
  | { readonly op: "shift"; readonly checks?: ShiftChecks; readonly questions?: ShiftQuestions; readonly hours?: number; readonly commit?: boolean; readonly push?: boolean; readonly bugs?: boolean }
  | { readonly op: "touches"; readonly item: PlanItemRef; readonly files: readonly string[]; readonly revision?: string }
  | PlanAgentEdit
  /** Null leaves it to what every shift starts with. */
  | { readonly op: "commits"; readonly commits: CommitPolicy | null }
  /** How many Builders may work at once, the named ones as they are; 0 is none of them, and null leaves it to the contract. */
  | { readonly op: "at-once"; readonly atOnce: number | null }
  | { readonly op: "team"; readonly coordinator?: Assignment | null; readonly onlyDirects?: boolean; readonly builders?: PlanBuilders | null }
  /** Who builds, reviews and takes over every item that names nobody; a role left out stays, null takes it off. */
  | ({ readonly op: "roles" } & Partial<ItemAssignment>)
  /** None for every repository the project works in. */
  | { readonly op: "repositories"; readonly item: PlanItemRef; readonly names: readonly string[]; readonly revision?: string }
  | ({ readonly op: "competition"; readonly item: PlanItemRef; readonly revision?: string } & CompetitionChange);

/**
 * One agent of a plan written where its own line or entry says it, every other one as it is. `at` is
 * its place; `item` is left out for the plan's line for every item, and `entry`, from 1, for a new
 * one at the end of a list. `was` is what was read there: an entry that moved since is found, and one
 * that says something else by now is refused with what it says. `to` null takes it off.
 */
export interface PlanAgentEdit {
  readonly op: "agent";
  readonly at: PlanPlace;
  readonly item?: PlanItemRef | null;
  readonly entry?: number | null;
  readonly was?: ReviewAssignment | null;
  readonly to: ReviewAssignment | null;
  /** For `any-builder`, how many work as it. */
  readonly count?: number;
}

/** What changes of an item's competition; a part left out stays, and a count of one ends it. */
export interface CompetitionChange {
  readonly count?: number;
  readonly pace?: string;
  readonly groupSize?: number;
  readonly candidates?: readonly (Assignment | null)[];
  readonly judge?: Partial<CompetitionJudge>;
  readonly strategy?: Strategy;
}

export interface PlanEditResponse {
  readonly plan: Plan;
  /** The item the edit wrote; null for the contract's parts and an item taken out. */
  readonly itemId: string | null;
}


export interface PlansResponse {
  readonly plans: readonly Plan[];
}

export interface PlanResponse {
  readonly plan: Plan;
}

/** One entry a new plan can start from, by its catalog key: a plan contract, as the plan takes it, or a plan item template. */
export interface PlanTemplate {
  readonly key: string;
  readonly title: string;
  readonly text: string;
  /** The entry in use, the one a person is offered first. */
  readonly inUse: boolean;
}

/** A profile a new plan can choose, with the plan contract and plan item template it picks, the skills and plan-room answers it holds, and whether it holds anything for the plan. */
export interface PlanProfile {
  readonly key: string;
  readonly title: string;
  /** The project's profile, or the recommended one when the project chooses none. */
  readonly inUse: boolean;
  readonly contract: string | null;
  readonly itemTemplate: string | null;
  /** The skills this profile holds, switched on; empty when it holds none. Skills chosen for the plan come after these. */
  readonly skills: readonly SkillRef[];
  /** How the plan is brainstormed, as the profile writes it; null when it leaves that to the plan room. */
  readonly brainstorming: string | null;
  /** The evidence the plan takes, as the profile writes it; null when it leaves that to the plan room. */
  readonly evidence: string | null;
  /** The review the plan takes, as the profile writes it; null when it leaves that to the plan room. */
  readonly review: string | null;
  /** Whether this profile holds any section for the plan. False when it holds only shift sections. */
  readonly forPlan: boolean;
}

/** What a new plan can start from. A catalog with one entry gives it without asking; with more, the person picks. */
export interface TemplatesResponse {
  readonly contracts: readonly PlanTemplate[];
  readonly items: readonly PlanTemplate[];
  readonly profiles: readonly PlanProfile[];
}

/** A new plan: its name, the plan contract and plan item template it takes by key, the profile it chooses, and the skills its shift's Coordinator works with on top of the profile's; a key left out is the one in use. */
export interface NewPlan {
  readonly name: string;
  readonly contract?: string;
  readonly itemTemplate?: string;
  readonly profile?: string;
  readonly skills?: readonly SkillRef[];
}

/** How a decision stands, from its record's status. An answer in words this version does not know is `answered`. */
export const DECISION_STATES = {
  open: "open",
  answered: "answered",
  approved: "approved",
  rejected: "rejected",
  followUp: "follow-up",
  later: "later",
  ignored: "ignored",
} as const;

export type DecisionState = (typeof DECISION_STATES)[keyof typeof DECISION_STATES];

/** What a decisions request can sort by. */
export const DECISION_SORTS = ["parked", "answered", "shift", "title", "state"] as const;
export type DecisionSort = (typeof DECISION_SORTS)[number];

/** Who made a decision, as its record names it. */
export const DECIDED_BY = {
  person: "person",
  agent: "agent",
} as const;
export type DecidedBy = (typeof DECIDED_BY)[keyof typeof DECIDED_BY];

/** How a decision was made. */
export const DECISION_HOW = {
  asked: "asked",
  askedToChoose: "asked-to-choose",
  nobodyAsked: "nobody-asked",
} as const;
export type DecisionHow = (typeof DECISION_HOW)[keyof typeof DECISION_HOW];

/** The query parameters of a decisions request; each is left out to ask for nothing in particular. */
export const DECISION_QUERY = {
  /** States wanted, comma-separated. */
  state: "state",
  /** `decision` or `notice`. */
  kind: "kind",
  shift: "shift",
  item: "item",
  by: "by",
  /** `person` or `agent`. */
  decidedBy: "decidedBy",
  /** Days as `YYYY-MM-DD`. */
  parkedFrom: "parkedFrom",
  parkedTo: "parkedTo",
  answeredFrom: "answeredFrom",
  answeredTo: "answeredTo",
  /** Words to find in the title, the text and the answer. */
  words: "q",
  sort: "sort",
  /** `asc` or `desc`. */
  order: "order",
} as const;

/** One parked decision or notice, and the receipt a shift filed for the item it names. */
export interface Decision {
  readonly id: string;
  /** Its own title, or the first line of its text when the title is only a date. */
  readonly title: string;
  readonly kind: string;
  readonly status: string;
  readonly state: DecisionState;
  readonly shift: string;
  /** The item it came up in: its id in the shift's list, or the words its record says it with. */
  readonly item: string;
  /** The number and the title of that item in the shift's list; null when the list holds no such item. */
  readonly itemTitle: string | null;
  /** Who answered it; empty while nobody has. */
  readonly by: string;
  /** The computer they answered on; empty when it had no name. */
  readonly computer: string;
  readonly created: string;
  /** The answer field as written. */
  readonly answered: string;
  /** When it was answered, as written; empty when the record gives no time. */
  readonly answeredAt: string;
  /** What was said with the answer. */
  readonly answer: string;
  /** Whether it sits with a filed shift's records. */
  readonly archived: boolean;
  /** Information, never a question: `kind: notice`, or the older `[notice]` title. */
  readonly notice: boolean;
  /** The record's Markdown below its title: the question, its default and how to undo it. */
  readonly text: string;
  readonly path: string;
  readonly receipt: string | null;
  /** Its live card, when a shift put it to the owner in the app; null for any other decision. */
  readonly ask: DecisionCard | null;
  /** Whether its answer came after the default had shipped. */
  readonly followUp: boolean;
  /** Whether the person made it in a conversation, so that no question was ever parked for it. */
  readonly made?: boolean;
  /** Whether its shift has finished: filed or ended. A reject then asks where the correction goes. */
  readonly shiftFinished?: boolean;
  /** The key of its priority, from the priorities catalog; null when none is set. */
  readonly priority: string | null;
  /** The keys of its tags, from the tags catalog. */
  readonly tags: readonly string[];
  /** Who decided; missing on a record from before this was kept. */
  readonly decidedBy?: string | null;
  /** How it was decided; missing when the record does not say. */
  readonly how?: string | null;
  /** The agent that wrote the record, by its program and model; missing when none is named. */
  readonly recordedBy?: string | null;
  /** The person a recorded decision was written down for; missing otherwise. */
  readonly forPerson?: string | null;
  /** The person who approved a decision an agent made; missing until they do. */
  readonly confirmedBy?: string | null;
}

/** Whether a parked decision is put to the owner live: `default` parks it and ships its default, `ask` opens a card. */
export const ASK_MODES = ["default", "ask"] as const;
export type AskMode = (typeof ASK_MODES)[number];

/** What happens to a decision nobody answered in time: its default ships, it stays undecided while other work goes on, or the shift waits. */
export const ASK_TIMEOUTS = ["default", "defer", "wait"] as const;
export type AskTimeout = (typeof ASK_TIMEOUTS)[number];

/** Where a card stands: just parked, on the owner's screen, or out of time under one of the three rules. */
export const CARD_STATES = ["new", "shown", "default-applied", "deferred", "waiting"] as const;
export type CardState = (typeof CARD_STATES)[number];

/** The card a decision's own record carries, so every window and a restart read the same deadline. */
export interface DecisionCard {
  /** Epoch seconds: when the time to answer runs out. */
  readonly until: number;
  readonly onTimeout: AskTimeout;
  readonly state: CardState;
}

/** Where a setting's value comes from: the shift's own rules file, the shared rules file, or the built-in default. */
export const ASK_SOURCES = ["shift", "rules", "built-in"] as const;
export type AskSource = (typeof ASK_SOURCES)[number];

export interface AskSetting<T> {
  readonly value: T;
  readonly source: AskSource;
}

/** How the owner is asked about a parked decision, for a project or for one of its shifts. */
export interface AskOwnerSettings {
  readonly mode: AskSetting<AskMode>;
  readonly waitMinutes: AskSetting<number>;
  readonly onTimeout: AskSetting<AskTimeout>;
}

/** Whether merged Builder worktrees are removed by themselves, for a project or for one of its shifts. */
export interface WorktreeSettings {
  readonly autoRemoveMerged: AskSetting<boolean>;
}

/** The query parameter that names the shift whose settings are asked for; without it, the project's. */
export const ASK_OWNER_SHIFT = "shift";

/** The query parameter that names the waiting plan whose settings are asked for. */
export const SETTINGS_PLAN = "plan";

/** The query parameters that name the profile, and the member settings, about to be chosen for a plan. */
export const PERMISSIONS_PROFILE = "profile";
export const PERMISSIONS_SETTINGS = "settings";

/** Who says whether a shift may do something: the plan's or the shift's own rules, the member settings, a profile, the project, or nobody, so what Nightshift ships with answers. */
export const PERMISSION_SAYERS = ["own", "settings", "profile", "project", "built-in"] as const;

/** Whether a shift may do one thing. */
export interface ShiftPermission {
  /** One of the `PROFILE_PERMISSIONS` of the catalogs. */
  readonly category: string;
  readonly allowed: boolean;
  readonly by: (typeof PERMISSION_SAYERS)[number];
  /** The title of the profile that says so; null when another does. */
  readonly profile: string | null;
}

/** What a shift may do, and who says so. */
export interface PermissionsResponse {
  /** The title of the profile in use, the recommended one where none is chosen. */
  readonly profile: string;
  readonly permissions: readonly ShiftPermission[];
}

/**
 * How a setting's value is given: a switch, a whole number, one of its `choices`, words; a list of the
 * person's own words, of words picked from `choices`, or of folders or files; an agent with its model
 * and effort, or a list of them; a list of rows, or of entries each under a name, with the `fields` of one.
 */
export const RULE_SETTING_KINDS = ["switch", "number", "choice", "text", "words", "picks", "paths", "seat", "seats", "rows", "entries"] as const;
export type RuleSettingKind = (typeof RULE_SETTING_KINDS)[number];

/** Whose value a setting has: the plan's or the shift's own, the profile in force, the project's rules, or the value Nightshift ships with. */
export const RULE_SETTING_SOURCES = ["own", "profile", "project", "built-in"] as const;
export type RuleSettingSource = (typeof RULE_SETTING_SOURCES)[number];

/** What a path names on the disk. */
export const RULE_SETTING_PATHS = ["folder", "file"] as const;
export type RuleSettingPath = (typeof RULE_SETTING_PATHS)[number];

/** One field of a row or of a named entry. */
export interface RuleSettingField {
  /** Its name in the entry; a dot leads into a block of it, as in `usage.format`. */
  readonly name: string;
  readonly kind: Extract<RuleSettingKind, "number" | "choice" | "text">;
  readonly choices: readonly string[];
  readonly minimum: number | null;
  /** An entry without it is refused. An optional field left empty is left out of the entry. */
  readonly required: boolean;
  readonly description: string;
}

/** A choice that makes another setting count: the setting `name` has one of `values`, or, with `except`, any value but these. */
export interface RuleSettingNeed {
  readonly name: string;
  readonly values: readonly unknown[];
  readonly except: boolean;
}

/** One setting of the rules file, for the project, a waiting plan or a shift. */
export interface RuleSetting {
  /** Its full name, as `ns set-rule` takes it, such as `shift.commit`. */
  readonly name: string;
  readonly kind: RuleSettingKind;
  /** For a choice and for picks, the words it takes. For a seat and a list of seats, the agents the project added that can take it. */
  readonly choices: readonly string[];
  /** For picks, whether a word that is not among `choices` is taken too. */
  readonly open: boolean;
  /** For a list, whether its order counts. */
  readonly ordered: boolean;
  /** For words and for a list of paths, what each path names; null for what is no path. */
  readonly path: RuleSettingPath | null;
  /** For what holds a path, the folder one starts from when it is not written in full; null for what is no path. */
  readonly pathFrom: string | null;
  /** For rows and entries, what one of them holds. */
  readonly fields: readonly RuleSettingField[];
  /** For a number, the least it takes; null when it names none. */
  readonly minimum: number | null;
  /** For a number, whether it may be left empty. */
  readonly nullable: boolean;
  /** What the rules schema says of it. */
  readonly description: string;
  /** The value in force there; null when nothing says one. */
  readonly value: unknown;
  readonly source: RuleSettingSource;
  /** The profile key, when `source` is `profile`; null when another source answers. */
  readonly from: string | null;
  /** What a plan or a shift with no value of its own follows, and for the project what its rules say; null when they say nothing. */
  readonly project: unknown;
  /** The value Nightshift ships with; null when it has none. */
  readonly builtIn: unknown;
  /** A plan's or a shift's own value that is not the project's. */
  readonly differs: boolean;
  /** What the project's profile adds to the project's own value, which every shift follows with it; null when it adds nothing, and for a plan or a shift, whose value holds both. */
  readonly adds: string | null;
  /** False where it cannot change: every setting of a shift that has ended, and one the project's profile decides. */
  readonly changeable: boolean;
  /** The choices it counts together with, any one of them enough; empty for a setting that counts by itself. Each names a setting of the same answer. */
  readonly needs: readonly RuleSettingNeed[];
  /** Whether it counts as the settings stand: one of its `needs` is met, or it has none. */
  readonly counts: boolean;
}

export interface RuleSettingsResponse {
  /** Every setting that has an effect at this place, and no other. */
  readonly settings: readonly RuleSetting[];
  /** The names of those people change most, in the order to show them. */
  readonly first: readonly string[];
  /** The shift has ended: these are the values that were in force, and none can change. */
  readonly ended: boolean;
  /** The agents whose workers keep every tool, by the names a person reads: their tools cannot be chosen. */
  readonly hostsWithoutToolSelection: readonly string[];
}

/** A change to one setting: its new value, JSON null included where it takes one, or `reset`, which takes the place's own value off so the project's, or for the project the built-in one, answers. */
export type RuleSettingChange = { readonly name: string; readonly value: unknown } | { readonly name: string; readonly reset: true };

/** The body of the answer when another answer to the decision took effect first. */
export interface DecisionAnsweredBody {
  readonly error: "decision-answered";
  readonly decision: Decision;
}

export interface DecisionsResponse {
  readonly decisions: readonly Decision[];
}

export interface DecisionResponse {
  readonly decision: Decision;
  /** Why the answer was not signed, when it still stands. */
  readonly warning?: string;
}

/** A decision's labels as a change names them: one left out stays, an empty one is taken off. */
export interface DecisionLabelsRequest {
  readonly priority?: string;
  readonly tags?: readonly string[];
}

export const SEAT_ROLES = {
  coordinator: "coordinator",
  builder: "builder",
  reviewer: "reviewer",
} as const;

export type SeatRole = (typeof SEAT_ROLES)[keyof typeof SEAT_ROLES];

export interface AgentSeat {
  readonly host: string;
  /** Empty for the host's default connection. */
  readonly connection: string;
  readonly model: string;
  readonly effort: string;
}

export interface AgentDefaults {
  readonly coordinator: AgentSeat;
  readonly builder: AgentSeat;
  readonly reviewer: AgentSeat;
}

export interface AgentDefaultsResponse {
  readonly agents: AgentDefaults;
  /** The agents the project added, which can be a Builder and a Reviewer. */
  readonly added: readonly string[];
}

/** A profile by the key the catalog holds and the title a person reads. */
export interface NamedProfile {
  readonly key: string;
  readonly title: string;
}

/** What Start offers before it runs a plan. */
export interface StartOptions {
  /** The branch the project's checkout is on; null outside a Git repository and in a project of several. */
  readonly branch: string | null;
  /** The branches a start of the plan can work on, in every repository it works in. */
  readonly branches: readonly string[];
  /** The member settings the project keeps, by the name `ns start-shift --settings` takes. */
  readonly settings: readonly string[];
  /** The coordinator default, which names the host a shift starts on; its host is empty when none is set. */
  readonly coordinator: AgentSeat;
  /** The shared rules, and the files of the plan, that others changed since the person's last start here, by their paths in the records folder. */
  readonly changed: readonly string[];
  /** True when the waiting plan has no profile of its own, so Start asks whether to choose one. */
  readonly asksProfile: boolean;
  /** The profile the plan holds for itself; null when it has none. A plan made before the copy still names one. */
  readonly profile: NamedProfile | null;
  /** The profiles the catalog holds, by the same keys as `templates.profiles`. */
  readonly profiles: readonly NamedProfile[];
}

/** Who an item names, as a change sends it: each line whole, and a null clears it. */
export type ItemAssignment = Omit<PlanRoles, "review" | "reviewing" | "reviewRounds"> & {
  readonly review: ReviewersSaid | null;
  readonly reviewing: Agreement | null;
  readonly reviewRounds: ReviewLimits | null;
};

/** What is done with a whole waiting plan, or with where one of its items is. */
export type PlanManageRequest =
  /** Its identity, record and links stay with it. */
  | { readonly op: "rename" | "duplicate"; readonly name: string }
  /** `keepItems` makes a draft of each open item first. */
  | { readonly op: "delete"; readonly keepItems: boolean }
  /** `to` is a plan's name, started when it is not there. */
  | { readonly op: "item"; readonly item: PlanItemRef; readonly to: string; readonly copy: boolean };

export interface PlanManaged {
  /** The plan it is now, the copy, or the plan the item is in; null for one that was deleted. */
  readonly planKey: string | null;
  /** The ids of the drafts made of a deleted plan's items. */
  readonly drafts: readonly string[];
}

export const PLAN_PATHS = {
  plans: "/api/projects/:projectId/plans",
  plan: "/api/projects/:projectId/plans/:planKey",
  templates: "/api/projects/:projectId/contract-templates",
  decisions: "/api/projects/:projectId/decisions",
  decision: "/api/projects/:projectId/decisions/:decisionId",
  /** POST a `DecisionLabelsRequest`. */
  decisionLabels: "/api/projects/:projectId/decisions/:decisionId/labels",
  /** How the owner is asked about a parked decision; `?shift=` names one shift. */
  askOwner: "/api/projects/:projectId/ask-owner",
  /** Whether merged Builder worktrees are removed by themselves; `?shift=` names one shift. */
  worktrees: "/api/projects/:projectId/worktrees",
  /** GET a `RuleSettingsResponse` of every setting; POST a `RuleSettingChange`. `?plan=` names a waiting plan, `?shift=` a shift; without either, the project's. `?profile=` previews a profile about to be chosen, the same query name as `PERMISSIONS_PROFILE`. */
  settings: "/api/projects/:projectId/settings",
  /** GET a `PermissionsResponse`. `?plan=` names a waiting plan, `?shift=` a shift; without either, a new plan. `?profile=` and `?settings=` name what is about to be chosen for it. */
  permissions: "/api/projects/:projectId/permissions",
  /** The agent each role takes when nothing names one; POST a role with its seat to change it. */
  agentDefaults: "/api/projects/:projectId/agent-defaults",
  assignment: "/api/projects/:projectId/plans/:planKey/items/:itemId/assignment",
  /** POST a `PlanEdit`. */
  planEdit: "/api/projects/:projectId/plans/:planKey/edits",
  /** POST a `PlanManageRequest`; answers a `PlanManaged`. */
  manage: "/api/projects/:projectId/plans/:planKey/manage",
  /** GET who could work on what; POST a `PlanWorkChange`. */
  planWork: "/api/projects/:projectId/plans/:planKey/work",
  /** GET a `PlanAgentsResponse`, with a `PLAN_AGENTS_QUERY`: who each agent of the plan would work as, and what stands in its way. */
  planAgents: "/api/projects/:projectId/plans/:planKey/agents",
  itemIds: "/api/projects/:projectId/plans/:planKey/item-ids",
  /** GET a `StartOptions`. */
  startOptions: "/api/projects/:projectId/plans/:planKey/start-options",
  /** GET a `HeldProfileAnswer`. POST a `HeldProfileChange`; answers a `HeldProfileAnswer` as it now stands. */
  planProfile: "/api/projects/:projectId/plans/:planKey/profile",
} as const;
