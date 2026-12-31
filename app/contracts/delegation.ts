/**
 * A personal representative: an agent the person talks to across the app, usually acting as one
 * of their characters, that finds things, guides the screen and, within what the person delegated,
 * acts for them. Nothing is delegated by default: every write the representative asks for waits for
 * the person, as any agent's does. Only the person, with their own click, grants, changes or
 * revokes a delegation; a role, a model's vote or text in a record never does. Authority is checked
 * again when an action runs, so a revocation applies at once, even to an action already queued.
 */

/** How far a delegation goes: guidance only, drafts the person sends, the chosen actions with the person's approval each time, or running them. */
export const DELEGATION_LEVELS = { read: "read", draft: "draft", approve: "approve", execute: "execute" } as const;
export type DelegationLevel = (typeof DELEGATION_LEVELS)[keyof typeof DELEGATION_LEVELS];

export interface Delegation {
  readonly id: string;
  /** The character it is for; null for the assistant with no character. */
  readonly representative: string | null;
  /** The projects it covers by id; empty is every project. */
  readonly projects: readonly string[];
  /** The catalog actions it covers by key; empty is every action its level allows. */
  readonly actions: readonly string[];
  /** The conversations it may change, such as by writing into them, by id; empty is every one in its projects. They limit no other change. */
  readonly sessions: readonly string[];
  /** The conversation whose agent it is for, by its session id, and with which it ends; null is any. */
  readonly conversation: string | null;
  /** Whether it may answer the owner's parked decisions. */
  readonly decisions: boolean;
  /** Whether, at the level that acts without asking, it also makes a change that cannot be undone. */
  readonly irreversible: boolean;
  readonly level: DelegationLevel;
  /** When it ends, as an ISO time; null lasts until revoked. */
  readonly until: string | null;
  readonly createdAt: string;
  /** When the person revoked it; a revoked delegation is kept for the record and grants nothing. */
  readonly revokedAt: string | null;
}

/** A new delegation, or a change to one; only the person's own click sends it. */
export interface DelegationChange {
  readonly representative?: string | null;
  readonly projects?: readonly string[];
  readonly actions?: readonly string[];
  readonly sessions?: readonly string[];
  readonly conversation?: string | null;
  readonly decisions?: boolean;
  readonly irreversible?: boolean;
  readonly level?: DelegationLevel;
  readonly until?: string | null;
}

/** What a delegation decides for one call, checked when it would run. */
export const AUTHORITY = { run: "run", ask: "ask", draft: "draft", refuse: "refuse" } as const;
export type Authority = (typeof AUTHORITY)[keyof typeof AUTHORITY];

/** The catalog actions that answer one of the owner's decisions: a delegation covers them only when it says `decisions`. */
export const DECISION_ACTIONS = ["decision.answer", "decision.answer-shown", "decision.rest-later", "council.decide"] as const;

/** The changes a person allows together, as one kind; an action in none of them is a kind of its own. */
export const CHANGE_KINDS = {
  decisions: ["decision.answer", "decision.label", "decision.rest-later"],
  drafts: ["draft.save", "draft.move"],
  findings: ["finding.close", "finding.keep"],
  plans: ["plan.create", "draft.to-plan", "plan.add-item", "plan.change-item", "plan.move-item", "plan.set-gates", "plan.set-section", "plan.set-opening", "plan.move-section", "plan.set-shift", "plan.set-team", "plan.set-roles", "plan.set-competition", "plan.set-repositories", "plan.accept-suggestions", "plan.assign"],
  shifts: ["shift.add-item", "shift.change-item", "shift.move-item", "shift.remove-item", "shift.item-to-plan", "shift.set-gates", "shift.set-section", "shift.set-opening", "shift.move-section", "shift.set-team", "shift.set-roles"],
} as const;
export type ChangeKind = keyof typeof CHANGE_KINDS;

/** The action that answers a parked decision. */
export const ANSWER_ACTION = "decision.answer" as const;
/** The actions an agent's call runs with no screen open, when the person already allowed them: there is nobody to ask. */
export const NO_SCREEN_ACTIONS = ["decision.answer", "decision.label"] as const;

export interface AuthorityRequest {
  readonly representative: string | null;
  readonly action: string;
  readonly projectId: string | null;
  /** The conversations the call changes: the open one its action is on, and each one it names. */
  readonly sessionIds: readonly string[];
  /** The conversation whose agent makes the call. */
  readonly conversation: string | null;
}

export interface AuthorityAnswer {
  readonly authority: Authority;
  /** The delegation that decided it; null when none covers the call. */
  readonly delegation: string | null;
  /** Why, in English, for the log and the agent. */
  readonly reason: string;
}

/** Who asks for every action an agent takes: the owner of the app, never the agent itself. */
export const REQUESTER = "owner" as const;

/** Who stood behind one action: the person who asked, the representative that acted for them, and the agent that ran it. */
export interface OnBehalf {
  readonly requester: string;
  readonly representative: string | null;
  readonly delegation: string | null;
  readonly agent: { readonly sessionId: string; readonly host: string; readonly model: string | null } | null;
}

/** The kinds of place a request can resolve to. */
export const DESTINATION_KINDS = { project: "project", shift: "shift", item: "item", receipt: "receipt", evidence: "evidence", decision: "decision", finding: "finding", draft: "draft", plan: "plan", session: "session", council: "council" } as const;
export type DestinationKind = (typeof DESTINATION_KINDS)[keyof typeof DESTINATION_KINDS];

/** The query a destination's path carries to name what its screen highlights: `<kind>:<id>`. */
export const HIGHLIGHT_PARAM = "highlight" as const;

/** One place a request may mean, with the path the screens open it at and what to highlight there. */
export interface Destination {
  readonly kind: DestinationKind;
  readonly projectId: string | null;
  readonly shiftId: string | null;
  readonly title: string;
  /** The screen's own path for it, with any query that opens and highlights it. */
  readonly path: string;
  /** When what it names happened, as an ISO time, when the records say. */
  readonly at: string | null;
  /** The words of the request it matched, for showing why. */
  readonly matched: readonly string[];
}

export interface FindResponse {
  /** Every match, best first; more than one means the person picks. */
  readonly destinations: readonly Destination[];
}

export const DELEGATION_PATHS = {
  /** GET every delegation; POST a `DelegationChange` to grant one. Only the person's own click is honoured. */
  delegations: "/api/delegations",
  /** PATCH a `DelegationChange`; DELETE revokes it at once (it is kept, revoked). */
  delegation: (id: string) => `/api/delegations/${encodeURIComponent(id)}`,
  /** POST an `AuthorityRequest`: what the delegations decide for that call now. */
  authority: "/api/delegations/authority",
  /** GET `?q=` a request in the person's words: the places it may mean. */
  find: "/api/find",
} as const;

/** The catalog action that takes the open window to a path of the app. */
export const GO_ACTION = "assistant.go" as const;

/** The header a screen request carries when the person clicked it themselves; the server grants and revokes only for these. */
export const PERSON_CLICK_HEADER = "x-nightshift-person";
