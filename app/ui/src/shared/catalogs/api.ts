import type { CatalogChange, CatalogChangeResult, CatalogCopiesChoice, CatalogCopiesResponse, CatalogEntryDetail, CatalogFoldersChange, CatalogFoldersResponse, CatalogRefusedBody, CatalogsResponse, ProfileCopy, ProfileReach } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_KEY_PARAM, CATALOGS_PATHS } from "@contracts/catalogs";
import { ERROR_CODES } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { ApiError, getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { CatalogPlace } from "./scopes";

/** The key the catalogs every project reads are cached under. */
const COMMON = "common";

const placeKey = (place: CatalogPlace): string => place ?? COMMON;

/** Each catalogs route, as a project's route and the common one every project reads. */
const ROUTES = {
  catalogs: { project: CATALOGS_PATHS.catalogs, common: CATALOGS_PATHS.common },
  entry: { project: CATALOGS_PATHS.entry, common: CATALOGS_PATHS.commonEntry },
  changes: { project: CATALOGS_PATHS.changes, common: CATALOGS_PATHS.commonChanges },
  folders: { project: CATALOGS_PATHS.folders, common: CATALOGS_PATHS.commonFolders },
} as const;

/** The address of `route` for the place: the project's own, or the common one when no project is named. */
const pathFor = (route: keyof typeof ROUTES, place: CatalogPlace, params: Readonly<Record<string, string>> = {}): string =>
  place === null ? fillPath(ROUTES[route].common, params) : fillPath(ROUTES[route].project, { ...params, projectId: place });

/** Every catalog, each as its tree. */
export const catalogsQuery = (place: CatalogPlace) =>
  queryOptions({ queryKey: QUERY_KEYS.catalogs(placeKey(place)), queryFn: ({ signal }) => getJson<CatalogsResponse>(pathFor("catalogs", place), signal) });

export const useCatalogs = (place: CatalogPlace, enabled = true) => useQuery({ ...catalogsQuery(place), enabled });

/** One entry's text and fields, as its file holds them now. */
export const readCatalogEntry = (place: CatalogPlace, catalog: string, key: string, signal?: AbortSignal) =>
  getJson<CatalogEntryDetail>(`${pathFor("entry", place, { catalog })}?${new URLSearchParams({ [CATALOG_KEY_PARAM]: key }).toString()}`, signal);

const catalogEntryQuery = (place: CatalogPlace, catalog: string, key: string) =>
  queryOptions({ queryKey: QUERY_KEYS.catalogEntry(placeKey(place), catalog, key), queryFn: ({ signal }) => readCatalogEntry(place, catalog, key, signal) });

/** One entry's text and fields, read when it opens. */
export const useCatalogEntry = (place: CatalogPlace, catalog: string, key: string) => useQuery(catalogEntryQuery(place, catalog, key));

/**
 * Saves an entry's text over the one it was written from. One that changed since, in another window or
 * an editor, is read into the page instead, which then shows what it says now, and nothing is sent.
 */
export const useCatalogSave = (place: CatalogPlace, catalog: string, key: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ change, over }: { readonly change: CatalogChange; readonly over: string }): Promise<boolean> => {
      const { text } = await queryClient.query({ ...catalogEntryQuery(place, catalog, key), staleTime: 0 });
      if (text !== over) return false;
      await changeCatalog(place, catalog, change);
      await refreshAfter(queryClient, place, change);
      return true;
    },
  });
};

/** What is added to one catalog, for every project or by a project's own settings: folders of more entries, and the file a new entry starts from. */
export const useCatalogFolders = (place: CatalogPlace, catalog: string) =>
  useQuery({ queryKey: QUERY_KEYS.catalogFolders(placeKey(place), catalog), queryFn: ({ signal }) => getJson<CatalogFoldersResponse>(pathFor("folders", place, { catalog }), signal) });

/** Sets what the person adds to one catalog in every project. */
export const useCommonFoldersChange = (catalog: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: CatalogFoldersChange) => sendJson<CatalogFoldersResponse>(pathFor("folders", null, { catalog }), "POST", change),
    onSuccess: () => refreshCatalogs(queryClient),
  });
};

/** What projects keep of the catalogs that one set for every project makes unneeded, and what differs from it. */
export const useCatalogCopies = () => useQuery({ queryKey: QUERY_KEYS.catalogCopies, queryFn: ({ signal }) => getJson<CatalogCopiesResponse>(CATALOGS_PATHS.copies, signal) });

/** Takes the chosen copies out of their projects. It may stop part way, so the catalogs are read again whatever came of it. */
export const useRemoveCopies = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (copies: CatalogCopiesChoice["copies"]) => sendJson<CatalogCopiesResponse>(CATALOGS_PATHS.copies, "POST", { copies } satisfies CatalogCopiesChoice),
    onSettled: () => refreshCatalogs(queryClient),
  });
};

export const changeCatalog = (place: CatalogPlace, catalog: string, change: CatalogChange) => sendJson<CatalogChangeResult>(pathFor("changes", place, { catalog }), "POST", change);

/** Has every read of the catalogs fetched again: a change shows wherever they are listed. */
export const refreshCatalogs = (queryClient: ReturnType<typeof useQueryClient>) => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.allCatalogs });

/** Has what a change touched read again: the catalogs, and the project's plans when one of them took an entry's item. */
export const refreshAfter = (queryClient: ReturnType<typeof useQueryClient>, place: CatalogPlace, change: CatalogChange) =>
  Promise.all([refreshCatalogs(queryClient), ...(change.action === CATALOG_ACTIONS.use && place !== null ? [queryClient.invalidateQueries({ queryKey: QUERY_KEYS.plans(place) })] : [])]);

/** Makes one change to a catalog and has what it touched read again, so the page shows the files as they now are. */
export const useCatalogChange = (place: CatalogPlace, catalog: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: CatalogChange) => changeCatalog(place, catalog, change),
    onSuccess: (_, change) => refreshAfter(queryClient, place, change),
  });
};

/** What the project's teammates lack of a profile. */
export const useProfileReach = (projectId: string, profile: string) =>
  useQuery({
    queryKey: QUERY_KEYS.profileReach(projectId, profile),
    queryFn: ({ signal }) => getJson<ProfileReach>(`${fillPath(CATALOGS_PATHS.profileReach, { projectId })}?${new URLSearchParams({ [CATALOG_KEY_PARAM]: profile }).toString()}`, signal),
  });

/** Copies to the project what its teammates lack of a profile; the catalogs are read again whatever came of it, since a copy may stop part way. */
export const useProfileCopy = (projectId: string, profile: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => sendJson<ProfileReach>(fillPath(CATALOGS_PATHS.profileReach, { projectId }), "POST", { profile } satisfies ProfileCopy),
    onSettled: () => refreshCatalogs(queryClient),
  });
};

/** What the server said about a change it did not make: why it refused, or what the text gets wrong. */
export const refusalOf = (error: unknown): CatalogRefusedBody | null => {
  if (!(error instanceof ApiError)) return null;
  if (error.code !== ERROR_CODES.catalogRefused && error.code !== ERROR_CODES.catalogBroken) return null;
  return typeof error.body === "object" && error.body !== null ? (error.body as CatalogRefusedBody) : null;
};
