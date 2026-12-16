import type { Plan, PlanItem, PlanRoles } from "@contracts/plans";

/** A plan whose contract names no roles, so every item falls back to the project's defaults. */
export const NO_ROLES: PlanRoles = { worker: null, review: null, fallback: [] };

/** An item that says none of its parts, for a screen whose test is not about them. */
export const NO_PARTS: Pick<PlanItem, "what" | "verify" | "evidence" | "commit" | "revision"> = { what: null, verify: null, evidence: null, commit: null, revision: "r1" };

/** A plan that lacks nothing and whose contract has no sections. */
export const NOTHING_LACKS: Pick<Plan, "sections" | "lacks" | "run"> = { sections: [], lacks: [], run: null };
