import type { DelegationChange, DelegationLevel } from "@contracts/delegation";
import { DELEGATION_LEVELS } from "@contracts/delegation";
import { nullableTextArgument, textListArgument } from "@shared/catalog/arguments";

// What a delegation call carries, read loudly: a wrong shape says which argument and why.

const isLevel = (value: unknown): value is DelegationLevel => Object.values<unknown>(DELEGATION_LEVELS).includes(value);

/** A new delegation or a change to one from a call: only the fields it names. */
export const delegationChangeArgument = (args: Readonly<Record<string, unknown>>): DelegationChange => {
  const change: { -readonly [K in keyof DelegationChange]: DelegationChange[K] } = {};
  if (args.representative !== undefined) change.representative = nullableTextArgument(args.representative, "representative");
  if (args.projects !== undefined) change.projects = textListArgument(args.projects, "projects");
  if (args.actions !== undefined) change.actions = textListArgument(args.actions, "actions");
  if (args.sessions !== undefined) change.sessions = textListArgument(args.sessions, "sessions");
  if (args.decisions !== undefined) {
    if (typeof args.decisions !== "boolean") throw new Error("decisions must be true or false");
    change.decisions = args.decisions;
  }
  if (args.level !== undefined) {
    if (!isLevel(args.level)) throw new Error(`level must be one of ${Object.values(DELEGATION_LEVELS).join(", ")}`);
    change.level = args.level;
  }
  if (args.until !== undefined) {
    const until = nullableTextArgument(args.until, "until");
    if (until !== null && Number.isNaN(new Date(until).getTime())) throw new Error("until must be an ISO time or null");
    change.until = until;
  }
  return change;
};

/** Every field a delegation has, for a grant or a change; only the fields named are set. */
export const delegationFieldsSchema = {
  representative: { type: ["string", "null"], description: "The character it is for, by id; null for the assistant with no character." },
  projects: { type: "array", items: { type: "string" }, description: "Project ids; empty is every project." },
  actions: { type: "array", items: { type: "string" }, description: "Catalog action keys; empty is every action its level allows." },
  sessions: { type: "array", items: { type: "string" }, description: "Session ids it may relay instructions to; empty is every session in its projects." },
  decisions: { type: "boolean", description: "Whether it may answer parked decisions." },
  level: { type: "string", enum: Object.values(DELEGATION_LEVELS) },
  until: { type: ["string", "null"], description: "When it ends, as an ISO time; null lasts until revoked." },
} as const;
