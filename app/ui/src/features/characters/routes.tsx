import type { RouteObject } from "react-router";
import { CHARACTERS_PAGE_PATHS } from "./paths";

export const charactersRoutes: RouteObject[] = [
  { path: CHARACTERS_PAGE_PATHS.all, lazy: async () => ({ Component: (await import("./CharactersPage")).CharactersPage }) },
];
