import type { ItemState } from "./punch-list.js";

export { ITEM_STATES, type ItemState } from "./punch-list.js";

/** A host, and the model and effort a shift reads after it. */
export interface Seat {
  readonly host: string;
  readonly model?: string;
  readonly effort?: string;
}

export type ReviewSeat = Seat | "none";

export interface PlanItem {
  /** Null until Start, or a write that needs one, gives the item its id. */
  readonly id: string | null;
  /** The item's place in the list, from 1. */
  readonly number: number;
  readonly title: string;
  readonly state: ItemState;
  readonly worker: Seat | null;
  readonly review: ReviewSeat | null;
  readonly fallback: readonly Seat[];
}

/** One waiting plan: its contract is the text above `## Items`, and its record is the attribution file. */
export interface Plan {
  readonly key: string;
  /** The plan's file, relative to the project. */
  readonly path: string | null;
  readonly name: string;
  readonly contract: string;
  /** The commands the contract's gates block names, each once. */
  readonly gates: readonly string[];
  readonly items: readonly PlanItem[];
  readonly record: string | null;
}

export interface PlansResponse {
  readonly plans: readonly Plan[];
}

export interface PlanResponse {
  readonly plan: Plan;
}

export interface ContractTemplate {
  readonly id: "punch-list";
  readonly source: "shipped";
  readonly text: string;
}

export interface TemplatesResponse {
  readonly templates: readonly ContractTemplate[];
}

/** How a decision stands, from its record's status. An answer in words this version does not know is `answered`. */
export const DECISION_STATES = {
  open: "open",
  answered: "answered",
  approved: "approved",
  rejected: "rejected",
  followUp: "follow-up",
  ignored: "ignored",
} as const;

export type DecisionState = (typeof DECISION_STATES)[keyof typeof DECISION_STATES];

/** What a decisions request can sort by. */
export const DECISION_SORTS = ["parked", "answered", "run", "title", "state"] as const;
export type DecisionSort = (typeof DECISION_SORTS)[number];

/** The query parameters of a decisions request; each is left out to ask for nothing in particular. */
export const DECISION_QUERY = {
  /** States wanted, comma-separated. */
  state: "state",
  /** `decision` or `notice`. */
  kind: "kind",
  run: "run",
  item: "item",
  by: "by",
  /** Days as `YYYY-MM-DD`. */
  parkedFrom: "parkedFrom",
  parkedTo: "parkedTo",
  answeredFrom: "answeredFrom",
  answeredTo: "answeredTo",
  /** Words to find in the title, the text and the answer. */
  words: "q",
  sort: "sort",
  /** `asc` or `desc`. */
  order: "order",
} as const;

/** One parked decision or notice, and the receipt a shift filed for the item it names. */
export interface Decision {
  readonly id: string;
  /** Its own title, or the first line of its text when the title is only a date. */
  readonly title: string;
  readonly kind: string;
  readonly status: string;
  readonly state: DecisionState;
  readonly run: string;
  readonly item: string;
  readonly by: string;
  readonly created: string;
  /** The answer field as written. */
  readonly answered: string;
  /** When it was answered, as written; empty when the record gives no time. */
  readonly answeredAt: string;
  /** What was said with the answer. */
  readonly answer: string;
  /** Whether it sits with a filed shift's records. */
  readonly archived: boolean;
  /** Information, never a question: `kind: notice`, or the older `[notice]` title. */
  readonly notice: boolean;
  /** The record's Markdown below its title: the question, its default and how to undo it. */
  readonly text: string;
  readonly path: string;
  readonly receipt: string | null;
}

export interface DecisionsResponse {
  readonly decisions: readonly Decision[];
}

export interface DecisionResponse {
  readonly decision: Decision;
}

export const WORKER_ROLES = {
  coordinator: "coordinator",
  helper: "helper",
  reviewer: "reviewer",
} as const;

export type WorkerRole = (typeof WORKER_ROLES)[keyof typeof WORKER_ROLES];

export interface WorkerSeat {
  readonly host: string;
  readonly model: string;
  readonly effort: string;
}

export interface WorkerDefaults {
  readonly coordinator: WorkerSeat;
  readonly helper: WorkerSeat;
  readonly reviewer: WorkerSeat;
}

export interface WorkersResponse {
  readonly workers: WorkerDefaults;
}

/** What Start offers before it runs a plan. */
export interface StartOptions {
  /** The branch the project's checkout is on; null outside a Git repository. */
  readonly branch: string | null;
  readonly branches: readonly string[];
  /** The member settings the project keeps, by the name `ns start-run --settings` takes. */
  readonly settings: readonly string[];
  /** The coordinator default, which names the host a shift starts on; its host is empty when none is set. */
  readonly coordinator: WorkerSeat;
}

/** Who an item names, as a change sends it. A null clears that line. */
export interface ItemAssignment {
  readonly worker: Seat | null;
  readonly review: ReviewSeat | null;
  readonly fallback: readonly Seat[];
}


export const PLAN_PATHS = {
  plans: "/api/projects/:projectId/plans",
  plan: "/api/projects/:projectId/plans/:planKey",
  templates: "/api/projects/:projectId/contract-templates",
  decisions: "/api/projects/:projectId/decisions",
  decision: "/api/projects/:projectId/decisions/:decisionId",
  workers: "/api/projects/:projectId/workers",
  assignment: "/api/projects/:projectId/plans/:planKey/items/:itemId/assignment",
  itemIds: "/api/projects/:projectId/plans/:planKey/item-ids",
  startOptions: "/api/projects/:projectId/start-options",
} as const;
