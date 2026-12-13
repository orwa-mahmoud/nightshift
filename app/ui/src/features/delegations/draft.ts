import type { Delegation, DelegationChange, DelegationLevel } from "@contracts/delegation";
import { DELEGATION_LEVELS } from "@contracts/delegation";

/** A delegation as the form holds it while the person writes it. */
export interface DelegationDraft {
  /** The character's id; null for the assistant with no character. */
  readonly representative: string | null;
  readonly projects: readonly string[];
  readonly actions: readonly string[];
  readonly sessions: readonly string[];
  readonly decisions: boolean;
  readonly level: DelegationLevel;
  /** A local date and time as the field holds it; empty lasts until revoked. */
  readonly until: string;
}

/** Nothing is delegated beyond guidance until the person says so. */
export const EMPTY_DRAFT: DelegationDraft = { representative: null, projects: [], actions: [], sessions: [], decisions: false, level: DELEGATION_LEVELS.read, until: "" };

const pad = (value: number): string => String(value).padStart(2, "0");

/** An ISO time as a local date-and-time field shows it. */
export const localTimeOf = (iso: string | null): string => {
  if (iso === null) return "";
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) throw new Error(`the delegation's end ${iso} is not a time`);
  return `${String(at.getFullYear())}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}T${pad(at.getHours())}:${pad(at.getMinutes())}`;
};

/** A local date-and-time field's value as an ISO time; empty is null, until revoked. */
export const isoTimeOf = (local: string): string | null => {
  if (local === "") return null;
  const at = new Date(local);
  if (Number.isNaN(at.getTime())) throw new Error(`${local} is not a date and time`);
  return at.toISOString();
};

export const draftOf = (delegation: Delegation): DelegationDraft => ({
  representative: delegation.representative,
  projects: [...delegation.projects],
  actions: [...delegation.actions],
  sessions: [...delegation.sessions],
  decisions: delegation.decisions,
  level: delegation.level,
  until: localTimeOf(delegation.until),
});

/** A new delegation: every field, so what it covers is said in full. */
export const grantOf = (draft: DelegationDraft): DelegationChange => ({
  representative: draft.representative,
  projects: [...draft.projects],
  actions: [...draft.actions],
  sessions: [...draft.sessions],
  decisions: draft.decisions,
  level: draft.level,
  until: isoTimeOf(draft.until),
});

const sameList = (left: readonly string[], right: readonly string[]): boolean => left.length === right.length && left.every((value, index) => value === right[index]);

/** A change to a delegation: only the fields the person changed. */
export const changeOf = (delegation: Delegation, draft: DelegationDraft): DelegationChange => {
  const until = isoTimeOf(draft.until);
  return {
    ...(draft.representative === delegation.representative ? {} : { representative: draft.representative }),
    ...(sameList(draft.projects, delegation.projects) ? {} : { projects: [...draft.projects] }),
    ...(sameList(draft.actions, delegation.actions) ? {} : { actions: [...draft.actions] }),
    ...(sameList(draft.sessions, delegation.sessions) ? {} : { sessions: [...draft.sessions] }),
    ...(draft.decisions === delegation.decisions ? {} : { decisions: draft.decisions }),
    ...(draft.level === delegation.level ? {} : { level: draft.level }),
    ...(draft.until === localTimeOf(delegation.until) ? {} : { until }),
  };
};

export const DELEGATION_STANDINGS = { active: "active", ended: "ended", revoked: "revoked" } as const;
export type DelegationStanding = (typeof DELEGATION_STANDINGS)[keyof typeof DELEGATION_STANDINGS];

/** Whether a delegation grants anything now: revoked and ended ones are kept for the record only. */
export const standingOf = (delegation: Delegation, now: Date): DelegationStanding => {
  if (delegation.revokedAt !== null) return DELEGATION_STANDINGS.revoked;
  if (delegation.until !== null && new Date(delegation.until).getTime() <= now.getTime()) return DELEGATION_STANDINGS.ended;
  return DELEGATION_STANDINGS.active;
};
