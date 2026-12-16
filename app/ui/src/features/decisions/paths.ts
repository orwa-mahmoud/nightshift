import { fillPath } from "@shared/api/paths";

export const DECISIONS_PAGE_PATHS = {
  all: "/decisions",
  /** The open decisions one after another, beside a conversation or on their own. */
  oneByOne: "/decisions/one-by-one",
} as const;

export const ONE_BY_ONE_PROJECT = "project";

/** Going through one project's decisions one by one, or every project's when it names none. */
export const oneByOnePath = (projectId: string): string => {
  const path = fillPath(DECISIONS_PAGE_PATHS.oneByOne, {});
  return projectId === "" ? path : `${path}?${new URLSearchParams({ [ONE_BY_ONE_PROJECT]: projectId }).toString()}`;
};
