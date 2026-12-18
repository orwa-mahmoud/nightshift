import { fillPath } from "@shared/api/paths";
import { PROJECT_PLAN_PATH } from "@shared/project-tabs";

export const PLANS_PAGE_PATHS = {
  plan: PROJECT_PLAN_PATH,
  council: "/projects/:projectId/plans/:planKey/councils/:councilId",
} as const;

export { projectPlanPath as planPagePath } from "@shared/project-tabs";

export const councilPagePath = (projectId: string, planKey: string, councilId: string): string => fillPath(PLANS_PAGE_PATHS.council, { projectId, planKey, councilId });
