import { type Assignment, type CompetitionJudge, type ItemAssignment, type PlanItemParts, type PlanRoles, type Seat, REVIEW_CHOICES } from "@contracts/plans";
import { isRecord, textArgument } from "@shared/catalog/arguments";
import { ASSIGNMENT_SCHEMA, assignmentGiven, assignmentsGiven } from "../assignment-arguments";
import { reviewerSaid } from "../assignments/lines";

/** The arguments of the actions on a waiting plan, and what a call says with them. */
export type Arguments = Readonly<Record<string, unknown>>;

export const PLAN = { type: "string", description: "The plan's key, as its link and the look-ups give it." } as const;
/** Who builds, reviews and takes over, for one item or for every item. */
export const ROLE_ARGUMENTS = {
  builder: ASSIGNMENT_SCHEMA,
  review: { ...ASSIGNMENT_SCHEMA, description: "As builder, or `none` for no review." },
  fallback: { type: ["string", "array", "null"], items: ASSIGNMENT_SCHEMA, description: "What takes over, in order, each as builder is and each naming its host; as text, separated by `;`. None clears it." },
} as const;
export const REVISION = { type: "string", description: "The revision it was read at. Given, the change is refused when someone changed that part since, and the answer says what it says now." } as const;
export const PARTS = {
  what: { type: "string", description: "What to build, as Markdown bullets. What it waits for is a bullet of its own: - After item 2." },
  verify: { type: "string", description: "How it is checked before it counts as done: the commands or the look at the screen." },
  evidence: { type: "string", description: "What shows the work to a reader, such as a screenshot's name." },
  commit: { type: "string", description: "The commit's message." },
} as const;

const PART_NAMES = ["title", "what", "verify", "evidence", "commit"] as const;

export const partsOf = (args: Arguments): PlanItemParts => Object.fromEntries(PART_NAMES.filter((name) => args[name] !== undefined).map((name) => [name, textArgument(args[name])]));

export const revisionOf = (args: Arguments) => (args.revision === undefined ? {} : { revision: textArgument(args.revision) });

/** Writes a seat a call names as its agent takes it. */
export type Placed = (seat: Seat) => Seat;

/** Who a competition's Judges are, as a call names them. */
export const judgeGiven = async (value: unknown, now: readonly Assignment[], placed: Placed): Promise<Partial<CompetitionJudge> | null> => {
  if (!isRecord(value)) return null;
  return { ...(typeof value.person === "boolean" ? { person: value.person } : {}), ...(typeof value.coordinator === "boolean" ? { coordinator: value.coordinator } : {}), ...(value.agents === undefined ? {} : { agents: await assignmentsGiven(value.agents, now, placed) }) };
};

/** What a call says of who builds, reviews and takes over, over what the lines say now. */
export const rolesGiven = async (args: Arguments, now: PlanRoles | undefined, placed: Placed): Promise<Partial<ItemAssignment>> => ({
  ...(args.builder === undefined ? {} : { builder: await assignmentGiven(args.builder, now?.builder ?? null, placed) }),
  ...(args.review === undefined ? {} : { review: args.review === REVIEW_CHOICES.none ? REVIEW_CHOICES.none : await assignmentGiven(args.review, reviewerSaid(now?.review), placed) }),
  ...(args.fallback === undefined ? {} : { fallback: await assignmentsGiven(args.fallback, now?.fallback ?? [], placed) }),
});
