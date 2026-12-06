import { PROJECT_RUN_PATH } from "@shared/project-tabs";

export const RUNS_PAGE_PATHS = {
  run: PROJECT_RUN_PATH,
  floor: `${PROJECT_RUN_PATH}/floor`,
} as const;
