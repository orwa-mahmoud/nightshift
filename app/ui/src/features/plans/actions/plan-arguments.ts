import { type Assignment, type CompetitionJudge, type ItemAssignment, type PlanItemParts, type PlanRoles, type ReviewLimits, type Seat, AGREEMENTS, REVIEW_CHOICES } from "@contracts/plans";
import { isRecord, textArgument } from "@shared/catalog/arguments";
import { ASSIGNMENT_SCHEMA, assignmentGiven, assignmentsGiven } from "../assignment-arguments";
import { reviewersNamed } from "../assignments/lines";

/** The arguments of the actions on a waiting plan, and what a call says with them. */
export type Arguments = Readonly<Record<string, unknown>>;

export const PLAN = { type: "string", description: "The plan's key, as its link and the look-ups give it." } as const;
/** Who builds, reviews and takes over, for one item or for every item. */
export const ROLE_ARGUMENTS = {
  builder: ASSIGNMENT_SCHEMA,
  review: { type: ["string", "object", "array", "null"], items: ASSIGNMENT_SCHEMA, description: "Who reads the finished work, each as builder is; as text, several separated by `;`. `none` is no review." },
  reviewing: { type: ["string", "null"], enum: [...Object.values(AGREEMENTS), null], description: "How several Reviewers agree. coordinator: each finding is fixed, or set aside by the Coordinator with a reason. majority: more than half of them approve. everyone: all of them approve." },
  reviewRounds: {
    type: ["object", "null"],
    properties: { soft: { type: ["integer", "null"], minimum: 1 }, hard: { type: ["integer", "null"], minimum: 1 } },
    additionalProperties: false,
    description: "The most rounds of review, whole: after round `soft` the Reviewer is asked to wrap up, after round `hard` no review starts and the Coordinator settles what is left. soft is below hard; null limits nothing.",
  },
  reviewMessage: { type: ["string", "null"], description: "What a Reviewer past the soft limit is told, on one line. Null is Nightshift's own words." },
  fallback: { type: ["string", "array", "null"], items: ASSIGNMENT_SCHEMA, description: "What takes over, in order, each as builder is and each naming its host; as text, separated by `;`. None clears it." },
} as const;
export const REVISION = { type: "string", description: "The revision it was read at. Given, the change is refused when someone changed that part since, and the answer says what it says now." } as const;
export const PARTS = {
  what: { type: "string", description: "What to build, as Markdown bullets. What it waits for is a bullet of its own: - After item 2." },
  verify: { type: "string", description: "How it is checked before it counts as done: the commands or the look at the screen." },
  evidence: { type: "string", description: "What shows the work to a reader, such as a screenshot's name." },
  commit: { type: "string", description: "The commit's message." },
  touches: { type: "string", description: "The files it touches, as paths in the project with commas between them, such as src/app.ts, docs/. Items that share none can be worked at the same time." },
  budget: { type: "string", description: "The most it may use, in time, tokens or both: soft 30m, hard 45m / 2M tokens. At soft it is wrapped up, at hard it is stopped." },
} as const;

const PART_NAMES = ["title", "what", "verify", "evidence", "commit", "touches", "budget"] as const;

export const partsOf = (args: Arguments): PlanItemParts => Object.fromEntries(PART_NAMES.filter((name) => args[name] !== undefined).map((name) => [name, textArgument(args[name])]));

export const revisionOf = (args: Arguments) => (args.revision === undefined ? {} : { revision: textArgument(args.revision) });

/** Writes a seat a call names as its agent takes it. */
export type Placed = (seat: Seat) => Seat;

/** Who a competition's Judges are, as a call names them. */
export const judgeGiven = async (value: unknown, now: readonly Assignment[], placed: Placed): Promise<Partial<CompetitionJudge> | null> => {
  if (!isRecord(value)) return null;
  return { ...(typeof value.person === "boolean" ? { person: value.person } : {}), ...(typeof value.coordinator === "boolean" ? { coordinator: value.coordinator } : {}), ...(value.agents === undefined ? {} : { agents: await assignmentsGiven(value.agents, now, placed) }) };
};

/** A line that lists nobody is taken off. */
const listed = (all: readonly Assignment[]) => (all.length === 0 ? null : all);

/** The limits a call sets; null for a call that limits nothing. */
const limitsGiven = (value: unknown): ReviewLimits | null => {
  if (!isRecord(value)) return null;
  const rounds = (said: unknown) => (typeof said === "number" ? said : null);
  const limits = { soft: rounds(value.soft), hard: rounds(value.hard) };
  return limits.soft === null && limits.hard === null ? null : limits;
};

/** The Reviewers a call names, one or a list, nobody by the choice of none, over those the line names now. */
const reviewGiven = async (value: unknown, now: PlanRoles | undefined, placed: Placed): Promise<ItemAssignment["review"]> => {
  if (value === REVIEW_CHOICES.none) return REVIEW_CHOICES.none;
  return listed(await assignmentsGiven(isRecord(value) ? [value] : value, reviewersNamed(now?.review ?? []), placed));
};

/** What a call says of who builds, reviews and takes over, over what the lines say now. */
export const rolesGiven = async (args: Arguments, now: PlanRoles | undefined, placed: Placed): Promise<Partial<ItemAssignment>> => ({
  ...(args.builder === undefined ? {} : { builder: await assignmentGiven(args.builder, now?.builder ?? null, placed) }),
  ...(args.review === undefined ? {} : { review: await reviewGiven(args.review, now, placed) }),
  ...(args.reviewing === undefined ? {} : { reviewing: Object.values(AGREEMENTS).find((way) => way === args.reviewing) ?? null }),
  ...(args.reviewRounds === undefined ? {} : { reviewRounds: limitsGiven(args.reviewRounds) }),
  ...(args.reviewMessage === undefined ? {} : { reviewMessage: args.reviewMessage === null ? null : textArgument(args.reviewMessage) }),
  ...(args.fallback === undefined ? {} : { fallback: await assignmentsGiven(args.fallback, now?.fallback ?? [], placed) }),
});
