import type { RouteObject } from "react-router";
import { CATALOGS_PAGE_PATHS } from "./paths";

export const catalogsRoutes: RouteObject[] = [
  { path: CATALOGS_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./CatalogsPage")).CatalogsPage }) },
];
