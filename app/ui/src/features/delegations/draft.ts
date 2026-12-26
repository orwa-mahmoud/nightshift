import type { Delegation, DelegationChange, DelegationLevel } from "@contracts/delegation";
import { DELEGATION_LEVELS } from "@contracts/delegation";
import { answersDecisions } from "@shared/delegation/change-words";
import { isoTimeOf, isPast } from "@shared/local-time";
import { sameList } from "@core/lists";

/** A delegation as the form holds it while the person writes it. */
export interface DelegationDraft {
  /** The character's id; null for the assistant with no character. */
  readonly representative: string | null;
  readonly projects: readonly string[];
  readonly actions: readonly string[];
  readonly sessions: readonly string[];
  /** Whether every change takes in answering the person's decisions; the changes named say it for themselves. */
  readonly decisions: boolean;
  /** Whether it also makes a change that cannot be undone, where it acts without asking. */
  readonly irreversible: boolean;
  readonly level: DelegationLevel;
  /** A local date and time as the field holds it; empty lasts until revoked. */
  readonly until: string;
}

/** Nothing is delegated beyond guidance until the person says so. */
export const EMPTY_DRAFT: DelegationDraft = { representative: null, projects: [], actions: [], sessions: [], decisions: false, irreversible: false, level: DELEGATION_LEVELS.read, until: "" };

const pad = (value: number): string => String(value).padStart(2, "0");

/** An ISO time as a local date-and-time field shows it. */
const localTimeOf = (iso: string | null): string => {
  if (iso === null) return "";
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) throw new Error(`the delegation's end ${iso} is not a time`);
  return `${String(at.getFullYear())}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}T${pad(at.getHours())}:${pad(at.getMinutes())}`;
};

export const draftOf = (delegation: Delegation): DelegationDraft => ({
  representative: delegation.representative,
  projects: [...delegation.projects],
  actions: [...delegation.actions],
  sessions: [...delegation.sessions],
  decisions: delegation.decisions,
  irreversible: delegation.irreversible,
  level: delegation.level,
  until: localTimeOf(delegation.until),
});

/** Whether a delegation at this level makes any change: one that only shows the way covers no change to pick. */
export const makesChanges = (level: DelegationLevel): boolean => level !== DELEGATION_LEVELS.read;

/** Whether a delegation at this level makes changes without asking, so one that cannot be undone has a choice of its own. */
export const actsAlone = (level: DelegationLevel): boolean => level === DELEGATION_LEVELS.execute;

/** Whether the draft also covers what cannot be undone: only a level that acts without asking can. */
const coversIrreversible = (draft: DelegationDraft): boolean => actsAlone(draft.level) && draft.irreversible;

/** The changes and the conversations the draft covers, empty for all: a level that changes nothing narrows to none. */
const coveredBy = (draft: DelegationDraft): Pick<DelegationDraft, "actions" | "sessions"> => (makesChanges(draft.level) ? draft : { actions: [], sessions: [] });

/** Whether it may answer the person's decisions: the changes it names say so, and only one for every change asks. */
const mayAnswer = (draft: DelegationDraft): boolean => {
  if (!makesChanges(draft.level)) return false;
  return draft.actions.length === 0 ? draft.decisions : answersDecisions(draft.actions);
};

/** Whether the draft ends at a time already past that it did not end at before; such an end is not taken. */
export const endsInThePast = (draft: DelegationDraft, initial: DelegationDraft, now: Date): boolean => draft.until !== initial.until && isPast(draft.until, now);

/** A new delegation: every field, so what it covers is said in full. */
export const grantOf = (draft: DelegationDraft): DelegationChange => ({
  representative: draft.representative,
  projects: [...draft.projects],
  actions: [...coveredBy(draft).actions],
  sessions: [...coveredBy(draft).sessions],
  decisions: mayAnswer(draft),
  irreversible: coversIrreversible(draft),
  level: draft.level,
  until: isoTimeOf(draft.until),
});

/** A change to a delegation: only the fields the person changed. */
export const changeOf = (delegation: Delegation, draft: DelegationDraft): DelegationChange => {
  const until = isoTimeOf(draft.until);
  const { actions, sessions } = coveredBy(draft);
  return {
    ...(draft.representative === delegation.representative ? {} : { representative: draft.representative }),
    ...(sameList(draft.projects, delegation.projects) ? {} : { projects: [...draft.projects] }),
    ...(sameList(actions, delegation.actions) ? {} : { actions: [...actions] }),
    ...(sameList(sessions, delegation.sessions) ? {} : { sessions: [...sessions] }),
    ...(mayAnswer(draft) === delegation.decisions ? {} : { decisions: mayAnswer(draft) }),
    ...(coversIrreversible(draft) === delegation.irreversible ? {} : { irreversible: coversIrreversible(draft) }),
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
