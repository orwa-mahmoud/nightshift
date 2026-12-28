import type { EffectiveCharacter } from "./characters.js";

/**
 * A planning council: any number of participants plan one project's work together in the Plan
 * Room, and the owner decides. Each participant is an ordinary plan conversation on its own host,
 * connection and model. Every setting below is a default the owner can change, per council and
 * per participant; nothing caps the participants, the rounds or the evidence read.
 */

/** What a participant is told of the council: each participant's latest position and the decisions since its last turn, or everything said, word for word. */
export const COUNCIL_CONTEXTS = { changes: "changes", transcript: "transcript" } as const;
export type CouncilContext = (typeof COUNCIL_CONTEXTS)[keyof typeof COUNCIL_CONTEXTS];

/** How many answer at once: everyone asked, one group at a time, or one after another. */
export const COUNCIL_PACES = { together: "together", groups: "groups", sequential: "sequential" } as const;
export type CouncilPace = (typeof COUNCIL_PACES)[keyof typeof COUNCIL_PACES];

/**
 * How far the participants go on their own: the owner directs every exchange; they exchange once
 * and bring each meaningful decision to the owner; or they review, challenge, correct and verify
 * until no position changes, within the scope the owner authorised.
 */
export const COUNCIL_AUTONOMY = { manual: "manual", collaborative: "collaborative", autonomous: "autonomous" } as const;
export type CouncilAutonomy = (typeof COUNCIL_AUTONOMY)[keyof typeof COUNCIL_AUTONOMY];

/** Who edits the plan: one participant (the one named, or the first), the participants named, the owner alone, or everyone. */
export const COUNCIL_EDITING = { one: "one", named: "named", owner: "owner", all: "all" } as const;
export type CouncilEditing = (typeof COUNCIL_EDITING)[keyof typeof COUNCIL_EDITING];

/** Who reads the plan back after an edit: nobody, a number of participants other than the editor, or the participants named. */
export const COUNCIL_VERIFYING = { off: "off", others: "others", named: "named" } as const;
export type CouncilVerifying = (typeof COUNCIL_VERIFYING)[keyof typeof COUNCIL_VERIFYING];

/** What the owner asks the council to do with a message. */
export const COUNCIL_ACTIONS = { ask: "ask", challenge: "challenge", verify: "verify", compare: "compare", apply: "apply" } as const;
export type CouncilAction = (typeof COUNCIL_ACTIONS)[keyof typeof COUNCIL_ACTIONS];

export interface CouncilSettings {
  readonly context: CouncilContext;
  /** No participant sees another's first answer to a question before giving its own. */
  readonly independentFirst: boolean;
  /** The order turns are taken in, by participant id; empty is the council's own order. A change may name a participant by its label, everywhere one is named. */
  readonly turns: readonly string[];
  readonly pace: CouncilPace;
  readonly autonomy: CouncilAutonomy;
  /** The decisions the participants bring to the owner, in the owner's words. */
  readonly ownerDecides: readonly string[];
  readonly editing: { readonly mode: CouncilEditing; readonly editors: readonly string[] };
  readonly verifying: { readonly mode: CouncilVerifying; readonly count: number; readonly verifiers: readonly string[] };
  /** Warn once a participant's usage reaches this many tokens; null warns never. */
  readonly warnAtTokens: number | null;
  /** Stop asking a participant once its usage reaches this many tokens; null sets no budget. */
  readonly budgetTokens: number | null;
}

/** A change to a council's settings: each part named is set, the rest stay. */
export type CouncilSettingsChange = Partial<CouncilSettings>;

/** Where a participant stands: waiting, answering, stopped at the council's budget, or out of the council. */
export const PARTICIPANT_STATES = { idle: "idle", answering: "answering", stopped: "stopped", left: "left" } as const;
export type ParticipantState = (typeof PARTICIPANT_STATES)[keyof typeof PARTICIPANT_STATES];

export interface CouncilSeat {
  readonly host: string;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

export interface CouncilParticipant {
  /** Stable across renames; what the council's record names it by. */
  readonly id: string;
  /** What the owner calls it, which `@` addresses. */
  readonly label: string;
  readonly seat: CouncilSeat;
  /** The plan conversation behind it. */
  readonly sessionId: string;
  readonly groups: readonly string[];
  /** What it is told, when set for it alone; null follows the council. */
  readonly context: CouncilContext | null;
  readonly state: ParticipantState;
  /** Whether it may edit the plan, by the council's editing setting. */
  readonly edits: boolean;
  /** Its actual usage after its last turn, in tokens, as its host reported it; null before any. */
  readonly usedTokens: number | null;
  /** The character that applies to it, and where it was chosen. */
  readonly character: EffectiveCharacter;
}

/** One participant as a council's start or a join names it. */
export interface ParticipantRequest {
  readonly host: string;
  readonly connection?: string;
  readonly model?: string;
  readonly effort?: string;
  readonly label?: string;
  readonly groups?: readonly string[];
  readonly context?: CouncilContext;
  /** The character it acts as; left out, the project's or the person's choice applies, if any. */
  readonly character?: string;
}

/** A change to one participant: its label, its groups or what it is told; null on `context` follows the council. */
export interface ParticipantChange {
  readonly label?: string;
  readonly groups?: readonly string[];
  readonly context?: CouncilContext | null;
  /** A character for it alone; null follows the project's or the person's choice again. */
  readonly character?: string | null;
}

export const COUNCIL_ENTRY_KINDS = {
  asked: "asked",
  answered: "answered",
  unanswered: "unanswered",
  edited: "edited",
  verified: "verified",
  decided: "decided",
  stopped: "stopped",
  joined: "joined",
  left: "left",
  usage: "usage",
} as const;

/** One thing said or done in the council, in order. */
export type CouncilEntry =
  | { readonly kind: "asked"; readonly question: number; readonly by: string; readonly action: CouncilAction; readonly to: readonly string[]; readonly text: string; readonly at: string }
  /** A participant's answer: given alone first, or after seeing the others'; `changed` says whether its position changed, when it said. */
  | { readonly kind: "answered"; readonly question: number; readonly participant: string; readonly independent: boolean; readonly changed: boolean | null; readonly text: string; readonly at: string }
  /** A participant asked that gave no answer: its turn failed, or it could not be asked; `why` when that was said. */
  | { readonly kind: "unanswered"; readonly participant: string; readonly why: string | null; readonly at: string }
  /** The plan edited from one revision to the next; `to` null when the edit was refused as made on an older revision. */
  | { readonly kind: "edited"; readonly participant: string; readonly from: string; readonly to: string | null; readonly at: string }
  | { readonly kind: "verified"; readonly participant: string; readonly revision: string; readonly text: string; readonly at: string }
  | { readonly kind: "decided"; readonly question: number; readonly by: string; readonly text: string; readonly at: string }
  /** The round going on, stopped before everyone asked had answered. */
  | { readonly kind: "stopped"; readonly by: string; readonly at: string }
  | { readonly kind: "joined"; readonly participant: string; readonly at: string }
  | { readonly kind: "left"; readonly participant: string; readonly at: string }
  /** A participant's usage reached the owner's warning, or its budget, which stops its turns. */
  | { readonly kind: "usage"; readonly participant: string; readonly tokens: number; readonly budget: boolean; readonly at: string };

export interface CouncilSummary {
  readonly id: string;
  readonly projectId: string;
  /** The waiting plan it works on, by its key. */
  readonly planKey: string;
  readonly title: string;
  readonly createdAt: string;
  /** Whether a round is going on now. */
  readonly busy: boolean;
}

/** What the computer and the agents running now can take, reported, never turned into a cap. */
export interface CouncilCapacity {
  readonly cpus: number;
  /** Conversations of the app running an agent now, by host. */
  readonly running: Readonly<Record<string, number>>;
}

export interface CouncilDetail {
  readonly council: CouncilSummary;
  readonly settings: CouncilSettings;
  readonly participants: readonly CouncilParticipant[];
  readonly entries: readonly CouncilEntry[];
  /** The plan's revision now; an edit names the revision it was made on. */
  readonly planRevision: string | null;
  readonly capacity: CouncilCapacity;
}

export interface StartCouncilRequest {
  readonly projectId: string;
  readonly planKey: string;
  readonly participants: readonly ParticipantRequest[];
  readonly settings?: CouncilSettingsChange;
}

/** A message to the council: to everyone, a group or one participant, as its `@names` say, or as `to` names them. */
export interface CouncilMessageRequest {
  readonly text: string;
  readonly action?: CouncilAction;
  /** Participants or groups by id or label; left out, the `@names` in the text decide, and none is everyone. */
  readonly to?: readonly string[];
}

/** The owner's answer to a question, recorded on the plan's record with every participant's position. */
export interface CouncilDecisionRequest {
  readonly question: number;
  readonly text: string;
}

/** What the list answers: the councils, and the settings one starts with where its start names none. */
export interface CouncilList {
  readonly councils: readonly CouncilSummary[];
  readonly defaults: CouncilSettings;
}

export const COUNCIL_PATHS = {
  councils: "/api/councils",
  /** GET a council, PATCH its settings, DELETE it with its participants' conversations. */
  council: (id: string) => `/api/councils/${encodeURIComponent(id)}`,
  participants: (id: string) => `/api/councils/${encodeURIComponent(id)}/participants`,
  participant: (id: string, participant: string) => `/api/councils/${encodeURIComponent(id)}/participants/${encodeURIComponent(participant)}`,
  messages: (id: string) => `/api/councils/${encodeURIComponent(id)}/messages`,
  decisions: (id: string) => `/api/councils/${encodeURIComponent(id)}/decisions`,
  stop: (id: string) => `/api/councils/${encodeURIComponent(id)}/stop`,
} as const;

/** The council's plan tools each participant's conversation has: read the plan, and, for an editor, edit it. */
export const COUNCIL_TOOLS = { read: "council_plan_read", edit: "council_plan_edit" } as const;
