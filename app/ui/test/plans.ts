import type { PlanRoles } from "@contracts/plans";

/** A plan whose contract names no roles, so every item falls back to the project's defaults. */
export const NO_ROLES: PlanRoles = { worker: null, review: null, fallback: [] };
