/** The catalogs page, and the query parameters it keeps its place in. */
export const CATALOGS_PAGE_PATHS = {
  all: "/catalogs",
} as const;

/** The project whose team entries the page shows. */
export const CATALOG_PROJECT_PARAM = "project" as const;

/** The address of the catalogs page, open on one project's team entries when `projectId` is given. */
export const catalogsPath = (projectId?: string): string =>
  projectId === undefined ? CATALOGS_PAGE_PATHS.all : `${CATALOGS_PAGE_PATHS.all}?${new URLSearchParams({ [CATALOG_PROJECT_PARAM]: projectId }).toString()}`;
