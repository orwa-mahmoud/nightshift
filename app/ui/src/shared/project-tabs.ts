import { fillPath } from "@shared/api/paths";

export const PROJECTS_LIST_PATH = "/";
/** Names the project whose setup the list opens. */
export const SET_UP_PARAM = "setup";
/** The link that opens a project's setup. */
export const projectSetUpPath = (projectId: string): string => `${PROJECTS_LIST_PATH}?${new URLSearchParams({ [SET_UP_PARAM]: projectId }).toString()}`;
/** The folder every project sits under; on its own it leads to the list. */
export const PROJECTS_FOLDER_PATH = "/projects";
export const PROJECT_PATH = "/projects/:projectId";
export const PROJECT_SHIFT_PATH = "/projects/:projectId/shifts/:shiftId";
/** The address a shift's page had before, with whatever follows it; a saved link to it goes to the shift's page. */
export const FORMER_SHIFT_PATH = "/projects/:projectId/runs/:shiftId/*";
export const PROJECT_PLAN_PATH = "/projects/:projectId/plans/:planKey";
export const PROJECT_TABS = ["shifts", "plans", "drafts", "decisions", "findings", "archive", "history", "health", "settings"] as const;
export type ProjectTab = (typeof PROJECT_TABS)[number];
export const PROJECT_TAB_PARAM = "tab";

/** The tab a project page had for its catalogs, which now have a page of their own; a link that still names it goes there. */
export const FORMER_CATALOGS_TAB = "catalogs";

export const isProjectTab = (value: string | null): value is ProjectTab => value !== null && (PROJECT_TABS as readonly string[]).includes(value);

/** The link to one tab of a project's page. */
export const projectTabPath = (projectId: string, tab: ProjectTab): string =>
  `${fillPath(PROJECT_PATH, { projectId })}?${new URLSearchParams({ [PROJECT_TAB_PARAM]: tab }).toString()}`;

/** The link to one shift's page. */
export const projectShiftPath = (projectId: string, shiftId: string): string => fillPath(PROJECT_SHIFT_PATH, { projectId, shiftId });

/** The link to one plan's page. */
export const projectPlanPath = (projectId: string, planKey: string): string => fillPath(PROJECT_PLAN_PATH, { projectId, planKey });
