import { MORE_PAGE_PATHS } from "@shared/more-pages";

export const ATTESTATION_PAGE_PATHS = {
  all: MORE_PAGE_PATHS.attestation,
} as const;

/** The address parameter that holds the project the page shows. */
export const PROJECT_PARAM = "project";
