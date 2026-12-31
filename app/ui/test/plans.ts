import type { AssignedAgents, Plan, PlanAgent, PlanItem, PlanPlace, PlanRoles, PlanWork, TemplatesResponse, PlanProfile } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS } from "@contracts/plans";

/** A plan whose contract names no roles, so every item falls back to the project's defaults. */
export const NO_ROLES: PlanRoles = { builder: null, review: [], reviewing: null, reviewRounds: null, reviewMessage: null, fallback: [] };

/** A plan the Coordinator works alone. */
export const ALONE: AssignedAgents = { coordinator: 1, builder: 0, reviewer: 0, judge: 0 };

/** An item that says none of its parts, for a screen whose test is not about them. */
export const NO_PARTS: Pick<PlanItem, "what" | "verify" | "evidence" | "shows" | "commit" | "touches" | "budget" | "limits" | "receipt" | "revision" | "repositories" | "assigned"> = { what: null, verify: null, evidence: null, shows: null, commit: null, touches: null, budget: null, limits: null, receipt: null, revision: "r1", repositories: null, assigned: ALONE };

/** A plan that lacks nothing, whose contract has no sections and whose date cannot be read. */
export const NOTHING_LACKS: Pick<Plan, "gatesText" | "sections" | "lacks" | "itemFields" | "shift" | "team" | "assigned" | "repositories" | "created"> = { gatesText: { heading: "", text: "", revision: "g0" }, created: null, assigned: ALONE, repositories: [], sections: [], lacks: [], itemFields: [], shift: null, team: { coordinator: null, onlyDirects: false, builders: null, commits: { value: "builders", source: "built-in" } } };

/** Nothing known about who could work on what, for a screen whose test is not about it. */
export const NO_WORK: PlanWork = { order: { items: [], together: [], inTurn: [], waiting: [], unclear: [] }, history: [], suggestions: [], asksFirst: [] };

/** One agent of a plan as it would work, on a host and model its own line names unless the test says otherwise. */
export const planAgent = (place: PlanPlace, host: string | null, over: Partial<PlanAgent> & { readonly model?: PlanAgent["model"] } = {}): PlanAgent => ({
  place,
  number: null,
  count: 1,
  item: null,
  host: host === null ? null : { value: host, from: ASSIGNMENT_ORIGINS.assignment },
  connection: null,
  model: null,
  effort: null,
  character: null,
  renamedFrom: null,
  skills: [],
  problems: [],
  ...over,
});

/** A project whose catalogs offer a new plan nothing to choose. */
export const NO_TEMPLATES: TemplatesResponse = { contracts: [], items: [], profiles: [] };

/** A profile that holds nothing yet, with what a test gives it. */
export const profileOf = (key: string, title: string, held: Partial<PlanProfile> = {}): PlanProfile => ({ key, title, inUse: false, contract: null, itemTemplate: null, skills: [], brainstorming: null, evidence: null, review: null, forPlan: true, ...held });
