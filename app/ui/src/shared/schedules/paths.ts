export const SCHEDULES_PAGE_PATHS = {
  all: "/schedules",
} as const;

/** What the schedules page reads to open a new schedule already set to start one project's plan. */
export const SCHEDULE_PRESET_PARAMS = { project: "project", plan: "plan" } as const;

/** The schedules page with a new schedule open, set to start `plan` in `projectId`. */
export const schedulePlanPath = (projectId: string, plan: string) =>
  `${SCHEDULES_PAGE_PATHS.all}?${new URLSearchParams({ [SCHEDULE_PRESET_PARAMS.project]: projectId, [SCHEDULE_PRESET_PARAMS.plan]: plan }).toString()}`;
