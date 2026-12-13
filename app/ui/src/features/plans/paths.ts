import { fillPath } from "@shared/api/paths";

export const PLANS_PAGE_PATHS = {
  plan: "/projects/:projectId/plans/:planKey",
  council: "/projects/:projectId/plans/:planKey/councils/:councilId",
} as const;

export const planPagePath = (projectId: string, planKey: string): string => fillPath(PLANS_PAGE_PATHS.plan, { projectId, planKey });

export const councilPagePath = (projectId: string, planKey: string, councilId: string): string => fillPath(PLANS_PAGE_PATHS.council, { projectId, planKey, councilId });
