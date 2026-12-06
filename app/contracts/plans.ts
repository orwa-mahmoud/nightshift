/** A host, and the model and effort a shift reads after it. */
export interface Seat {
  readonly host: string;
  readonly model?: string;
  readonly effort?: string;
}

export type ReviewSeat = Seat | "none";

export const ITEM_STATES = {
  open: "open",
  ticked: "ticked",
  stopped: "stopped",
} as const;

export type ItemState = (typeof ITEM_STATES)[keyof typeof ITEM_STATES];

export interface PlanItem {
  readonly id: string;
  readonly title: string;
  readonly state: ItemState;
  readonly worker: Seat | null;
  readonly review: ReviewSeat | null;
  readonly fallback: readonly Seat[];
}

/** One waiting plan: its contract is the text above `## Items`, and its record is the attribution file. */
export interface Plan {
  readonly key: string;
  readonly name: string;
  readonly contract: string;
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

/** One parked decision, and the receipt a shift filed for the item it names. */
export interface Decision {
  readonly id: string;
  readonly title: string;
  readonly kind: string;
  readonly status: string;
  readonly run: string;
  readonly item: string;
  readonly by: string;
  readonly created: string;
  readonly answered: string;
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

/** Who an item names. A null clears that line. */
export interface ItemAssignment {
  readonly worker: Seat | null;
  readonly review: ReviewSeat | null;
  readonly fallback: readonly Seat[];
}

export interface AssignmentResponse {
  readonly assignment: ItemAssignment;
}

export const PLAN_PATHS = {
  plans: "/api/projects/:projectId/plans",
  plan: "/api/projects/:projectId/plans/:planKey",
  templates: "/api/projects/:projectId/contract-templates",
  decisions: "/api/projects/:projectId/decisions",
  decision: "/api/projects/:projectId/decisions/:decisionId",
  workers: "/api/projects/:projectId/workers",
  assignment: "/api/projects/:projectId/plans/:planKey/items/:itemId/assignment",
  runAssignment: "/api/projects/:projectId/punch-lists/:runName/items/:itemId/assignment",
  planItems: "/api/projects/:projectId/plan-items",
  planRecords: "/api/projects/:projectId/plan-records",
} as const;
