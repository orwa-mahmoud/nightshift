/**
 * A plan's proposal board in the Plan Room: an optional view beside editing the plan and talking
 * to the council. Ideas wait on it apart from the approved plan, and the person moves each through
 * the stages they choose. It is never a second punch list: an accepted proposal becomes part of
 * the plan through the same locked, revision-checked write the council uses, keeping item ids,
 * dependencies and assignments. Solo work is a board with no participants; group work routes
 * proposals to council participants.
 */

/** The stages a proposal can go through. A board's workflow lists them in any order, any number of times, or none. */
export const PROPOSAL_STAGES = {
  propose: "propose",
  review: "review",
  challenge: "challenge",
  revise: "revise",
  approve: "approve",
  verify: "verify",
  sequence: "sequence",
  dispatch: "dispatch",
} as const;
export type ProposalStage = (typeof PROPOSAL_STAGES)[keyof typeof PROPOSAL_STAGES];

/** Where a proposal stands: open on the board, accepted into the plan, set aside unaccepted, or kept for later. */
export const PROPOSAL_STATES = { open: "open", accepted: "accepted", setAside: "set-aside", later: "later" } as const;
export type ProposalState = (typeof PROPOSAL_STATES)[keyof typeof PROPOSAL_STATES];

/** What a proposal is about: one idea, one section of the plan, or the whole plan. */
export const PROPOSAL_SCOPES = { idea: "idea", section: "section", plan: "plan" } as const;
export type ProposalScope = (typeof PROPOSAL_SCOPES)[keyof typeof PROPOSAL_SCOPES];

/** How a proposal goes to the participants it is routed to: each on their own, all at once seeing each other, or one after another. */
export const ROUTE_MODES = { independent: "independent", together: "together", ordered: "ordered" } as const;
export type RouteMode = (typeof ROUTE_MODES)[keyof typeof ROUTE_MODES];

/** One version of a proposal's text, with the plan revision it was written against. */
export interface ProposalRevision {
  readonly number: number;
  readonly text: string;
  readonly by: string;
  readonly planRevision: string | null;
  readonly at: string;
}

/** One time a proposal was sent to participants: its stage, how, which revision, and who has still to answer. */
export interface ProposalRoute {
  readonly stage: ProposalStage;
  /** The participants it went to, by council participant id. */
  readonly to: readonly string[];
  readonly mode: RouteMode;
  readonly revision: number;
  /** Those still answering; empty once every answer came or the round ended. */
  readonly waiting: readonly string[];
  readonly at: string;
}

/** What one participant said about a proposal on one route, with its evidence. */
export interface ProposalResponse {
  readonly participant: string;
  readonly stage: ProposalStage;
  /** The revision it answered. */
  readonly revision: number;
  readonly text: string;
  /** Whether it holds the proposal as it stands; null when it gave no position. */
  readonly agrees: boolean | null;
  readonly at: string;
}

export interface Proposal {
  readonly id: string;
  readonly title: string;
  readonly scope: ProposalScope;
  /** For a section: the plan heading or item id it is about. */
  readonly target: string | null;
  readonly state: ProposalState;
  /** The stage it is in now; null before it enters the workflow. */
  readonly stage: ProposalStage | null;
  /** Who put it on the board: the person, a participant, or a representative. */
  readonly by: string;
  readonly revisions: readonly ProposalRevision[];
  readonly responses: readonly ProposalResponse[];
  readonly routes: readonly ProposalRoute[];
  /** Whether the participants' latest answers to its latest revision disagree. */
  readonly disagreement: boolean;
  /** Its stages, when set for it alone; null follows the board's workflow. */
  readonly workflow: readonly ProposalStage[] | null;
  /** Its place on the board; the person's order. */
  readonly position: number;
  /** When it was accepted, the plan revision that holds it. */
  readonly acceptedRevision: string | null;
  /** The plan item an accepted idea became. */
  readonly itemId: string | null;
  /** The proposal it was combined into; set aside with it. */
  readonly combinedInto: string | null;
  /** Once accepted, whether the plan as saved now still holds it, and what of it is missing. */
  readonly saved: { readonly holds: boolean; readonly missing: readonly string[] } | null;
}

/**
 * The lines around one change in a section or plan proposal's text: the text to find (exactly
 * once in the plan), then what it becomes. Text outside the blocks explains the proposal.
 */
export const BOARD_EDIT_MARKERS = { find: "<<<<<<< find", replace: "=======", end: ">>>>>>> replace" } as const;

/** How a part of the plan changed since the revision approved for launch. */
export const PLAN_CHANGE_KINDS = { added: "added", removed: "removed", edited: "edited" } as const;
export type PlanChangeKind = (typeof PLAN_CHANGE_KINDS)[keyof typeof PLAN_CHANGE_KINDS];

/** One part of the plan that changed: an item by its id, or its place in the list while it has none; null for the plan above its items. */
export interface PlanChange {
  readonly kind: PlanChangeKind;
  readonly itemId: string | null;
  readonly title: string;
}

/** A proposed order of the plan's open items. An item is named by its number: the one its title carries, else its place in the plan. */
export interface SequencePreview {
  /** Each item, with the open items it waits for. */
  readonly order: readonly { readonly itemId: string; readonly number: number; readonly title: string; readonly after: readonly number[] }[];
  /** Items that wait on one another in a circle. */
  readonly cycles: readonly (readonly number[])[];
  /** Items that wait for one that is not in the plan, or, `later`, for an open one written after them. */
  readonly unmet: readonly { readonly item: number; readonly waitsFor: number; readonly later: boolean }[];
}

export interface BoardDetail {
  /** Goes up with every change; a change names the revision it was made from. */
  readonly revision: number;
  readonly projectId: string;
  readonly planKey: string;
  /** The council it routes to; null for a board worked alone. */
  readonly councilId: string | null;
  /** The board's stages, in order; the person's to change. */
  readonly workflow: readonly ProposalStage[];
  readonly proposals: readonly Proposal[];
  readonly planRevision: string | null;
  readonly sequence: SequencePreview;
  /** The revision approved for launch and by whom; null until the person approves one. */
  readonly approved: { readonly revision: string; readonly by: string; readonly at: string } | null;
  /** The shift the approved revision was dispatched as, once it was; null before. */
  readonly dispatched: { readonly revision: string; readonly shift: string | null; readonly failure: string | null; readonly at: string } | null;
  /** Why the approval was not signed, when it still stands. */
  readonly warning?: string;
}

/** A change to the board, one per request. `revision` is the board's own revision the change was made from; an older one is refused with the board as it stands. */
export type BoardChange =
  | { readonly op: "add"; readonly title: string; readonly text: string; readonly scope: ProposalScope; readonly target?: string; readonly boardRevision: number }
  | { readonly op: "revise"; readonly id: string; readonly text: string; readonly boardRevision: number }
  | { readonly op: "route"; readonly id: string; readonly stage: ProposalStage; readonly to: readonly string[]; readonly mode: RouteMode; readonly boardRevision: number }
  | { readonly op: "state"; readonly id: string; readonly state: ProposalState; readonly boardRevision: number }
  /** Move a proposal to place `to` on the board, from 0: the index in the board's order, which is each proposal's `position` after it. */
  | { readonly op: "move"; readonly id: string; readonly to: number; readonly boardRevision: number }
  | { readonly op: "workflow"; readonly id?: string; readonly stages: readonly ProposalStage[] | null; readonly boardRevision: number }
  /** Accept: write the proposal's latest revision into the plan, from the plan revision named. */
  | { readonly op: "accept"; readonly id: string; readonly planRevision: string; readonly boardRevision: number }
  /**
   * Move the plan's open item `itemId`, its id or its place in the list while it has none, to place
   * `to` among the plan's open items, from 0, by rewriting the plan from the plan revision named: its
   * whole block moves, every id, assignment and link stays as written, what waits for it still does,
   * and closed items keep their places. The sequence preview after it flags any item now written
   * before one it comes after.
   */
  | { readonly op: "moveItem"; readonly itemId: string; readonly to: number; readonly planRevision: string; readonly boardRevision: number }
  /** Combine proposals into one new proposal; the originals are set aside with a link to it. */
  | { readonly op: "combine"; readonly ids: readonly string[]; readonly title: string; readonly text: string; readonly boardRevision: number }
  /** Approve the plan's current revision for launch; approval alone launches nothing. */
  | { readonly op: "approve"; readonly planRevision: string; readonly boardRevision: number }
  /** Dispatch the approved revision once, through the plan's Start; refused when the plan moved on since the approval. */
  /** A dispatch the person did not click is made for `representative` and needs a delegation that runs it. */
  | { readonly op: "dispatch"; readonly planRevision: string; readonly host: string; readonly connection?: string; readonly model?: string; readonly effort?: string; readonly representative?: string | null; readonly boardRevision: number };

/** The catalog action a representative's dispatch is weighed as by the delegations. */
export const BOARD_DISPATCH_ACTION = "board.dispatch" as const;

/** Why a change was refused; each answer carries the board as it stands. */
export const BOARD_ERROR_CODES = {
  /** The change was made from an older board revision. */
  boardChanged: "board-changed",
  /** The change named a plan revision the plan has moved on from; the body carries the plan now. */
  planChanged: "plan-changed",
  /** The plan changed since the revision approved for launch; the body names what changed. */
  approvalOutdated: "approval-outdated",
  /** No delegation lets the representative run this. */
  notAuthorized: "not-authorized",
} as const;

export type BoardRefusal =
  | { readonly error: typeof BOARD_ERROR_CODES.boardChanged; readonly board: BoardDetail }
  | { readonly error: typeof BOARD_ERROR_CODES.planChanged; readonly board: BoardDetail; readonly plan: { readonly revision: string; readonly text: string } }
  | { readonly error: typeof BOARD_ERROR_CODES.approvalOutdated; readonly board: BoardDetail; readonly changes: readonly PlanChange[] }
  | { readonly error: typeof BOARD_ERROR_CODES.notAuthorized; readonly board: BoardDetail; readonly detail: string };

export const BOARD_PATHS = {
  /** GET the board of a plan; POST a `BoardChange`, answered with the board after it, or a `BoardRefusal` (409, or 403 for `notAuthorized`). */
  board: "/api/projects/:projectId/plans/:planKey/board",
} as const;
