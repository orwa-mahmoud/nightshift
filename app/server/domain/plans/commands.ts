import { ERROR_CODES } from "../../../contracts/api.js";
import type { ReviewSeat, Seat, WorkerRole } from "../../../contracts/plans.js";
import { WORKER_ROLES } from "../../../contracts/plans.js";
import { PlansError } from "./errors.js";
import { trimTrailing } from "../text.js";

const ROLES = new Set<string>(Object.values(WORKER_ROLES));
const ANSWERS = new Set(["approve", "reject", "follow-up", "ignore"]);
const RECORD_ACTIONS = new Set(["proposed", "approved", "reviewed"]);
const ITEM_ID = /^[a-z0-9]+$/;

const objectOf = (value: unknown): Record<string, unknown> | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;

const only = (body: Record<string, unknown>, allowed: readonly string[]): void => {
  for (const key of Object.keys(body)) {
    if (!allowed.includes(key)) throw new PlansError(ERROR_CODES.invalidRequest);
  }
};

const text = (value: unknown): string => {
  if (typeof value !== "string" || value.includes("\n") || value.includes("\r")) throw new PlansError(ERROR_CODES.invalidRequest);
  return value;
};

/** The words after a Worker, Review or Fallback colon, or `none`. */
export const parseSeat = (spec: string): ReviewSeat | undefined => {
  const trimmed = spec.trim();
  if (trimmed === "") return undefined;
  if (trimmed === "none") return "none";
  const words = trimmed.split(/\s+/);
  const host = words[0];
  if (host === undefined) return undefined;
  let model: string | undefined;
  let effort: string | undefined;
  for (let index = 1; index < words.length; index += 1) {
    const word = words[index];
    const next = words[index + 1];
    if ((word === "model" || word === "effort") && next !== undefined) {
      if (word === "model") model = next;
      else effort = next;
      index += 1;
      continue;
    }
    return undefined;
  }
  const seat: { host: string; model?: string; effort?: string } = { host };
  if (model !== undefined) seat.model = model;
  if (effort !== undefined) seat.effort = effort;
  return seat;
};

/** `<host>`, plus `model` and `effort` when the seat names them. */
export const renderSeat = (seat: Seat): string => {
  let line = seat.host;
  if (seat.model !== undefined) line += ` model ${seat.model}`;
  if (seat.effort !== undefined) line += ` effort ${seat.effort}`;
  return line;
};

export const renderFallback = (seats: readonly Seat[]): string => seats.map(renderSeat).join("; ");

const seatFrom = (value: unknown): Seat => {
  const body = objectOf(value);
  if (body === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
  only(body, ["host", "model", "effort"]);
  if (typeof body.host !== "string" || body.host === "") throw new PlansError(ERROR_CODES.invalidRequest);
  const seat: { host: string; model?: string; effort?: string } = { host: body.host };
  if ("model" in body) {
    if (typeof body.model !== "string" || body.model === "") throw new PlansError(ERROR_CODES.invalidRequest);
    seat.model = body.model;
  }
  if ("effort" in body) {
    if (typeof body.effort !== "string" || body.effort === "" || seat.model === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
    seat.effort = body.effort;
  }
  return seat;
};

export interface RoleUpdate {
  readonly role: WorkerRole;
  readonly host?: string;
  readonly model?: string;
  readonly effort?: string;
}

export const parseRoleUpdate = (value: unknown): RoleUpdate => {
  const body = objectOf(value);
  if (body === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
  only(body, ["role", "host", "model", "effort"]);
  if (typeof body.role !== "string" || !ROLES.has(body.role)) throw new PlansError(ERROR_CODES.invalidRequest);
  const update: { role: WorkerRole; host?: string; model?: string; effort?: string } = { role: body.role as WorkerRole };
  let named = false;
  for (const key of ["host", "model", "effort"] as const) {
    if (!(key in body)) continue;
    update[key] = text(body[key]);
    named = true;
  }
  if (!named) throw new PlansError(ERROR_CODES.invalidRequest);
  return update;
};

export const roleArgs = (project: string, update: RoleUpdate): string[] => {
  const args = ["workers", "--project", project, "--role", update.role];
  if (update.host !== undefined) args.push("--host", update.host);
  if (update.model !== undefined) args.push("--model", update.model);
  if (update.effort !== undefined) args.push("--effort", update.effort);
  return args;
};

export interface AssignmentUpdate {
  readonly worker?: Seat | null;
  readonly review?: ReviewSeat | null;
  readonly fallback?: readonly Seat[] | null;
}

const reviewFrom = (value: unknown): ReviewSeat | null => {
  if (value === null || value === "none") return value;
  return seatFrom(value);
};

const fallbackFrom = (value: unknown): readonly Seat[] | null => {
  if (value === null) return null;
  if (!Array.isArray(value)) throw new PlansError(ERROR_CODES.invalidRequest);
  return value.map(seatFrom);
};

/** A review seat as the command line takes it: empty to clear it, `none` for no review. */
const reviewArgument = (review: ReviewSeat | null): string => {
  if (review === null) return "";
  return review === "none" ? review : renderSeat(review);
};

export const parseAssignment = (value: unknown): AssignmentUpdate => {
  const body = objectOf(value);
  if (body === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
  only(body, ["worker", "review", "fallback"]);
  const update: { worker?: Seat | null; review?: ReviewSeat | null; fallback?: readonly Seat[] | null } = {};
  if ("worker" in body) update.worker = body.worker === null ? null : seatFrom(body.worker);
  if ("review" in body) update.review = reviewFrom(body.review);
  if ("fallback" in body) update.fallback = fallbackFrom(body.fallback);
  if (update.worker === undefined && update.review === undefined && update.fallback === undefined) {
    throw new PlansError(ERROR_CODES.invalidRequest);
  }
  return update;
};

export const assignmentArgs = (project: string, target: { readonly plan?: string; readonly run?: string }, itemId: string, update: AssignmentUpdate): string[] => {
  if (!ITEM_ID.test(itemId)) throw new PlansError(ERROR_CODES.invalidRequest);
  const args = ["workers", "--project", project];
  if (target.plan !== undefined) args.push("--plan", target.plan);
  if (target.run !== undefined) args.push("--run", target.run);
  args.push("--item", itemId);
  if (update.worker !== undefined) args.push("--worker", update.worker === null ? "" : renderSeat(update.worker));
  if (update.review !== undefined) args.push("--review", reviewArgument(update.review));
  if (update.fallback !== undefined) args.push("--fallback", update.fallback === null || update.fallback.length === 0 ? "" : renderFallback(update.fallback));
  return args;
};

export const parsePlanName = (value: unknown): string => {
  const body = objectOf(value);
  if (body === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
  only(body, ["name"]);
  const name = text(body.name).trim();
  if (name === "") throw new PlansError(ERROR_CODES.invalidRequest);
  return name;
};

export interface PlanMove {
  readonly id: string;
  readonly from: string;
  readonly to: string;
  readonly copy: boolean;
}

export const parsePlanMove = (value: unknown): PlanMove => {
  const body = objectOf(value);
  if (body === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
  only(body, ["id", "from", "to", "copy"]);
  const id = text(body.id);
  if (!ITEM_ID.test(id)) throw new PlansError(ERROR_CODES.invalidRequest);
  const from = text(body.from).trim();
  const to = text(body.to).trim();
  if (from === "" || to === "") throw new PlansError(ERROR_CODES.invalidRequest);
  if ("copy" in body && typeof body.copy !== "boolean") throw new PlansError(ERROR_CODES.invalidRequest);
  return { id, from, to, copy: body.copy === true };
};

export const planMoveArgs = (project: string, move: PlanMove): string[] => {
  const args = ["plan-item", "--project", project, move.id, "--from", move.from, "--to", move.to];
  if (move.copy) args.push("--copy");
  return args;
};

export interface PlanRecordUpdate {
  readonly plan: string;
  readonly action: "proposed" | "approved" | "reviewed";
  readonly by?: string;
  readonly note?: string;
}

export const parsePlanRecord = (value: unknown): PlanRecordUpdate => {
  const body = objectOf(value);
  if (body === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
  only(body, ["plan", "action", "by", "note"]);
  const plan = text(body.plan).trim();
  const action = text(body.action);
  if (plan === "" || !RECORD_ACTIONS.has(action)) throw new PlansError(ERROR_CODES.invalidRequest);
  const update: { plan: string; action: "proposed" | "approved" | "reviewed"; by?: string; note?: string } = {
    plan,
    action: action as PlanRecordUpdate["action"],
  };
  if ("by" in body) update.by = text(body.by).trim();
  if ("note" in body) update.note = text(body.note);
  if (update.by === "") throw new PlansError(ERROR_CODES.invalidRequest);
  return update;
};

export const planRecordArgs = (project: string, update: PlanRecordUpdate): string[] => {
  const args = ["plan-record", "--project", project, "--plan", update.plan, "--action", update.action];
  if (update.by !== undefined) args.push("--by", update.by);
  if (update.note !== undefined) args.push("--note", update.note);
  return args;
};

export interface DecisionAnswer {
  readonly answer: "approve" | "reject" | "follow-up" | "ignore";
  readonly by?: string;
  readonly note?: string;
  readonly plan?: string;
}

export const parseDecisionAnswer = (value: unknown): DecisionAnswer => {
  const body = objectOf(value);
  if (body === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
  only(body, ["answer", "by", "note", "plan"]);
  const answer = text(body.answer);
  if (!ANSWERS.has(answer)) throw new PlansError(ERROR_CODES.invalidRequest);
  const update: { answer: DecisionAnswer["answer"]; by?: string; note?: string; plan?: string } = { answer: answer as DecisionAnswer["answer"] };
  if ("by" in body) update.by = text(body.by).trim();
  if ("note" in body) update.note = text(body.note);
  if ("plan" in body) update.plan = text(body.plan).trim();
  if (update.by === "" || update.plan === "") throw new PlansError(ERROR_CODES.invalidRequest);
  if (update.answer === "follow-up" && update.plan === undefined) throw new PlansError(ERROR_CODES.invalidRequest);
  return update;
};

export const decisionArgs = (project: string, id: string, update: DecisionAnswer): string[] => {
  if (!ITEM_ID.test(id)) throw new PlansError(ERROR_CODES.invalidRequest);
  const args = ["decide", "--project", project, id, update.answer];
  if (update.by !== undefined) args.push("--by", update.by);
  if (update.note !== undefined) args.push("--note", update.note);
  if (update.plan !== undefined) args.push("--plan", update.plan);
  return args;
};

export const planNewArgs = (project: string, name: string): string[] => ["plan-new", "--project", project, "--name", name];

/** The file name `ns plan-new` gives a plan. */
const PLAN_KEY_LIMIT = 60;

export const planKeyOf = (name: string): string => {
  let slug = "";
  for (const char of name) {
    const lower = char.toLowerCase();
    if (/[a-z0-9]/.test(lower)) slug += lower;
    else if (slug !== "" && !slug.endsWith("-")) slug += "-";
  }
  return trimTrailing(trimTrailing(slug, "-").slice(0, PLAN_KEY_LIMIT), "-");
};
