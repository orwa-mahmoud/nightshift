import { PROJECT_SHIFT_PATH } from "@shared/project-tabs";

export const SHIFTS_PAGE_PATHS = {
  shift: PROJECT_SHIFT_PATH,
  floor: `${PROJECT_SHIFT_PATH}/floor`,
} as const;
