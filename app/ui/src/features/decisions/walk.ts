import { DECISION_STATES } from "@contracts/plans";
import type { AnswerFields, ProjectDecision } from "@shared/decisions/answer";
import { decisionKey, NEW_ANSWER } from "@shared/decisions/answer";
import { useSyncExternalStore } from "react";

/**
 * Going through the open decisions one by one. The records say what is answered, whoever answered
 * it and in whichever window; a walk keeps only the order, the place in it, what was passed over
 * and what is filled in but not sent.
 */
export interface Walk {
  /** The project gone through; empty for every project. */
  readonly projectId: string;
  readonly order: readonly string[];
  /** The decision on the page; null once the walk is over. */
  readonly at: string | null;
  readonly skipped: readonly string[];
  /** The last one answered here, whose result the page shows. */
  readonly last: string | null;
  readonly forms: Readonly<Record<string, AnswerFields>>;
}

const isOpen = (decision: ProjectDecision): boolean => decision.state === DECISION_STATES.open;

/** The walk's decisions as they stand now, in its order. */
export const queueOf = (walk: Walk, decisions: readonly ProjectDecision[]): readonly ProjectDecision[] => {
  const byKey = new Map(decisions.map((decision) => [decisionKey(decision), decision]));
  return walk.order.flatMap((key) => byKey.get(key) ?? []);
};

export const leftIn = (walk: Walk, decisions: readonly ProjectDecision[]): readonly ProjectDecision[] => queueOf(walk, decisions).filter(isOpen);

/** The first one after `from` still open and not passed over, then the ones before it. */
const nextOpen = (walk: Walk, decisions: readonly ProjectDecision[], from: string | null): string | null => {
  const queue = queueOf(walk, decisions);
  const start = queue.findIndex((decision) => decisionKey(decision) === from) + 1;
  const found = [...queue.slice(start), ...queue.slice(0, start)].find((decision) => isOpen(decision) && decisionKey(decision) !== from && !walk.skipped.includes(decisionKey(decision)));
  return found === undefined ? null : decisionKey(found);
};

/**
 * A walk through `wanted`, at the first one still open. One already under way goes on when all it has
 * left is wanted, so what it decided so far stays in its summary. When `wanted` leaves some of those
 * out, a new walk covers `wanted` alone, and what was typed stays in the forms.
 */
export const begin = (before: Walk | null, projectId: string, wanted: readonly ProjectDecision[], decisions: readonly ProjectDecision[]): Walk => {
  const keys = wanted.map(decisionKey);
  const left = before?.projectId === projectId ? leftIn(before, decisions).map(decisionKey) : [];
  const goesOn = before !== null && left.length > 0 && left.every((key) => keys.includes(key));
  const walk: Walk = goesOn ? { ...before, order: [...before.order, ...keys.filter((key) => !before.order.includes(key))], skipped: [], last: null } : { projectId, order: keys, at: null, skipped: [], last: null, forms: before?.forms ?? {} };
  return { ...walk, at: nextOpen(walk, decisions, null) };
};

export const STEPS = ["here", "next", "back", "skip", "stop"] as const;
export type Step = (typeof STEPS)[number];

/** The walk one step on. Back stops at the first one, and passes answered ones too, to read what was said. */
export const stepped = (walk: Walk, step: Step, decisions: readonly ProjectDecision[]): Walk => {
  if (step === "here") return walk;
  if (step === "stop") return { ...walk, at: null, last: null };
  if (step === "back") {
    const queue = queueOf(walk, decisions);
    const at = walk.at === null ? queue.length : queue.findIndex((decision) => decisionKey(decision) === walk.at);
    const before = queue[Math.max(0, at - 1)];
    return before === undefined ? walk : { ...walk, at: decisionKey(before), last: null };
  }
  const passed = step === "skip" && walk.at !== null ? { ...walk, skipped: [...new Set([...walk.skipped, walk.at])] } : walk;
  return { ...passed, at: nextOpen(passed, decisions, walk.at), last: null };
};

/** The walk at `to`, as an arrow opens it, or at its end when null. One left open on the way forward counts as passed over. */
export const movedTo = (walk: Walk, to: string | null): Walk => {
  const place = (key: string | null): number => (key === null ? walk.order.length : walk.order.indexOf(key));
  const forward = walk.at !== null && place(to) > place(walk.at);
  return { ...walk, at: to, last: null, skipped: forward ? [...new Set([...walk.skipped, walk.at])] : walk.skipped };
};

/** The walk after `key` was answered: its result kept on the page, and the next one opened when it was the one shown. */
export const answeredIn = (walk: Walk, key: string, decisions: readonly ProjectDecision[]): Walk => {
  const forms = Object.fromEntries(Object.entries(walk.forms).filter(([of]) => of !== key));
  const next = { ...walk, forms, last: key };
  return walk.at === key ? { ...next, at: nextOpen(next, decisions, key) } : next;
};

/** What the form of the decision `key` holds. */
export const formOf = (walk: Walk, key: string): AnswerFields => walk.forms[key] ?? NEW_ANSWER;

const KEPT = "nightshift-decisions-one-by-one";

const listeners = new Set<() => void>();
let current: { readonly text: string | null; readonly walk: Walk | null } | undefined;

/** The window's walk: it outlives a reload, and each window has its own. */
export const walkNow = (): Walk | null => {
  const text = sessionStorage.getItem(KEPT);
  if (current?.text !== text) current = { text, walk: text === null ? null : (JSON.parse(text) as Walk) };
  return current.walk;
};

export const keepWalk = (walk: Walk): void => {
  sessionStorage.setItem(KEPT, JSON.stringify(walk));
  for (const listener of listeners) listener();
};

export const useWalk = (): Walk | null =>
  useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => { listeners.delete(listener); };
  }, walkNow);
