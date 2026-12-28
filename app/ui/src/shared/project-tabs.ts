import { type DestinationKind, HIGHLIGHT_PARAM } from "@contracts/delegation";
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
export const PROJECT_TABS = ["shifts", "plans", "drafts", "decisions", "findings", "archive", "history", "usage", "health", "settings"] as const;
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

const query = (params: Readonly<Record<string, string>>): string => new URLSearchParams(params).toString();

/** What the address calls one record to point out. */
const recordName = (kind: DestinationKind, id: string): string => `${kind}:${id}`;

/** The link to one record in the list a tab of a project's page shows, which opens there. */
export const projectRecordPath = (projectId: string, tab: ProjectTab, kind: DestinationKind, id: string): string => `${projectTabPath(projectId, tab)}&${query({ [HIGHLIGHT_PARAM]: recordName(kind, id) })}`;

/** Names the part of its page a shift shows. */
export const SHIFT_SECTION_PARAM = "section";
/** The parts of a shift's page that a link elsewhere leads to. */
export const SHIFT_SECTIONS = { settings: "settings", computer: "computer" } as const;
/** The link to what one shift uses of the computer. */
export const shiftComputerPath = (projectId: string, shiftId: string): string => `${projectShiftPath(projectId, shiftId)}?${query({ [SHIFT_SECTION_PARAM]: SHIFT_SECTIONS.computer })}`;

/** Names the part of its usage a project shows. */
export const HISTORY_VIEW_PARAM = "by";
/** The views of usage that a project's History tab used to hold; a link that still names one of them on History opens Usage. */
export const HISTORY_USAGE_VIEWS = ["time", "models", "computer"] as const;
/** The part of a project's usage that holds what its shifts use of the computer. */
export const HISTORY_COMPUTER_VIEW = "computer";
/** Whether a History address still names a usage view that now lives on the Usage tab. */
export const isHistoryUsageView = (value: string | null): value is (typeof HISTORY_USAGE_VIEWS)[number] =>
  value !== null && (HISTORY_USAGE_VIEWS as readonly string[]).includes(value);
/** The link to what a project's shifts use of the computer. */
export const projectComputerPath = (projectId: string): string => `${projectTabPath(projectId, "usage")}&${query({ [HISTORY_VIEW_PARAM]: HISTORY_COMPUTER_VIEW })}`;

/** Names the part a project's Health or Settings shows. */
export const PROJECT_PART_PARAM = "part";
/** The parts of a project's settings: how its shifts work, and what the people on it get of its records. */
export const SETTINGS_PARTS = { rules: "rules", team: "team" } as const;
export type SettingsPart = (typeof SETTINGS_PARTS)[keyof typeof SETTINGS_PARTS];
/** The part of Health that held what the team gets; a link that still names it opens that part of Settings. */
export const FORMER_SHARING_PART = "sharing";

/** Names the setting that a list of settings opens at. */
export const SETTING_PARAM = "setting";
/** The link to one setting of a project, by its name in the rules file. */
export const projectSettingPath = (projectId: string, setting: string): string => `${projectTabPath(projectId, "settings")}&${query({ [SETTING_PARAM]: setting })}`;
/** The link to one setting of a shift, by its name in the rules file. */
export const shiftSettingPath = (projectId: string, shiftId: string, setting: string): string =>
  `${projectShiftPath(projectId, shiftId)}?${query({ [SHIFT_SECTION_PARAM]: SHIFT_SECTIONS.settings, [SETTING_PARAM]: setting })}`;

/** The link to one plan's page. */
export const projectPlanPath = (projectId: string, planKey: string): string => fillPath(PROJECT_PLAN_PATH, { projectId, planKey });
