import { projectTabPath } from "@shared/project-tabs";

export const DECISIONS_PAGE_PATHS = {
  all: "/decisions",
} as const;

/** While the address holds it, the decisions of that list are gone through one by one, filling the screen. */
export const ONE_BY_ONE = "one-by-one";

/** Where the decisions of one project are listed, or every project's when it names none. */
export const decisionsPath = (projectId: string): string => (projectId === "" ? DECISIONS_PAGE_PATHS.all : projectTabPath(projectId, "decisions"));

/** Going through one project's decisions one by one, or every project's when it names none. */
export const oneByOnePath = (projectId: string): string => {
  const path = decisionsPath(projectId);
  return `${path}${path.includes("?") ? "&" : "?"}${new URLSearchParams({ [ONE_BY_ONE]: "on" }).toString()}`;
};
