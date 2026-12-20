/** A draft is worked out enough to become an item of a plan; an idea is not yet. */
export const DRAFT_KINDS = { draft: "draft", idea: "idea" } as const;
export type DraftKind = (typeof DRAFT_KINDS)[keyof typeof DRAFT_KINDS];

/** Where a draft stands: waiting, taken up by a plan, or dropped. */
export const DRAFT_STATES = { open: "open", planned: "planned", dropped: "dropped" } as const;
export type DraftState = (typeof DRAFT_STATES)[keyof typeof DRAFT_STATES];

/** Known work for a later shift, kept in a file of its own. */
export interface Draft {
  readonly id: string;
  readonly kind: DraftKind;
  readonly state: DraftState;
  readonly title: string;
  /** The Markdown below the title: the lines its item would have. */
  readonly body: string;
  /** The key of its priority, from the priorities catalog; null when none is set. */
  readonly priority: string | null;
  /** The keys of its tags, from the tags catalog. */
  readonly tags: readonly string[];
  /** The ids of the drafts that must be done first. */
  readonly after: readonly string[];
  /** What it came from, as Markdown; empty when it was written as it is. */
  readonly from: string;
  readonly created: string;
  /** The plan or shift that took it, as a Markdown link; empty while none did. */
  readonly plan: string;
  /** When it was dropped, and why. */
  readonly closed: string;
  /** Its file, relative to the project. */
  readonly path: string;
}

/** Timed work Hunt composed and left for later; Start moves it into a shift. */
export interface WorkOrder {
  readonly title: string;
  /** What the order says under its title, as Markdown. */
  readonly body: string;
  /** When it was composed, as its heading says. */
  readonly created: string;
  /** How many hours the shift runs, as the order says; empty for one that ends with its list. */
  readonly hours: string;
}

export interface DraftsResponse {
  /** The open ones first, in the order their page lists them, then the planned and the dropped. */
  readonly drafts: readonly Draft[];
  readonly orders: readonly WorkOrder[];
  /** The orders' file, relative to the project. */
  readonly ordersPath: string;
}

export interface DraftResponse {
  readonly draft: Draft;
}

/** A draft as it is written or changed: a field left out of a change stays as it is. */
export interface DraftFields {
  readonly title?: string;
  readonly kind?: DraftKind;
  readonly body?: string;
  /** A priority's key; empty for none. */
  readonly priority?: string;
  readonly tags?: readonly string[];
  readonly after?: readonly string[];
}

/** What closes a draft, or puts it back on the list. */
export const DRAFT_MOVES = ["drop", "reopen"] as const;
export type DraftMove = (typeof DRAFT_MOVES)[number];

export interface DraftMoveRequest {
  readonly move: DraftMove;
  /** Why it is dropped. */
  readonly reason?: string;
}

/** Puts drafts into a plan, in this order; a plan that is not there is started. */
export interface DraftsToPlanRequest {
  readonly drafts: readonly string[];
  readonly plan: string;
}

/** A priority or a tag, as its catalog gives it. */
export interface Label {
  readonly key: string;
  readonly name: string;
  /** When to use it. */
  readonly when: string;
  /** A colour name or `#rrggbb`; empty when it names none. */
  readonly color: string;
  /** Kept out of what a person picks from; a record may still carry it. */
  readonly hidden: boolean;
}

export interface LabelsResponse {
  /** In their order, the most urgent first. */
  readonly priorities: readonly Label[];
  readonly tags: readonly Label[];
}

export const DRAFT_PATHS = {
  drafts: "/api/projects/:projectId/drafts",
  draft: "/api/projects/:projectId/drafts/:draftId",
  move: "/api/projects/:projectId/drafts/:draftId/move",
  toPlan: "/api/projects/:projectId/drafts-to-plan",
  labels: "/api/projects/:projectId/labels",
} as const;
