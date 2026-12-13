import type { CatalogChange, CatalogChangeResult, CatalogEntryDetail, CatalogRefusedBody, CatalogsResponse } from "@contracts/catalogs";
import { CATALOG_KEY_PARAM, CATALOGS_PATHS } from "@contracts/catalogs";
import { ERROR_CODES } from "@contracts/api";
import { QUERY_KEYS } from "@core/constants";
import { ApiError, getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

/** Every catalog of the project, each as its tree. */
export const useCatalogs = (projectId: string) =>
  useQuery({ queryKey: QUERY_KEYS.catalogs(projectId), queryFn: () => getJson<CatalogsResponse>(fillPath(CATALOGS_PATHS.catalogs, { projectId })) });

/** One entry's text and fields, read when it opens. */
export const useCatalogEntry = (projectId: string, catalog: string, key: string) =>
  useQuery({
    queryKey: QUERY_KEYS.catalogEntry(projectId, catalog, key),
    queryFn: () =>
      getJson<CatalogEntryDetail>(`${fillPath(CATALOGS_PATHS.entry, { projectId, catalog })}?${new URLSearchParams({ [CATALOG_KEY_PARAM]: key }).toString()}`),
  });

export const changeCatalog = (projectId: string, catalog: string, change: CatalogChange) =>
  sendJson<CatalogChangeResult>(fillPath(CATALOGS_PATHS.changes, { projectId, catalog }), "POST", change);

/** Makes one change to a catalog and has the trees read again, so the page shows the files as they now are. */
export const useCatalogChange = (projectId: string, catalog: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: CatalogChange) => changeCatalog(projectId, catalog, change),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.catalogs(projectId) }),
  });
};

/** What the server said about a change it did not make: why it refused, or what the text gets wrong. */
export const refusalOf = (error: unknown): CatalogRefusedBody | null => {
  if (!(error instanceof ApiError)) return null;
  if (error.code !== ERROR_CODES.catalogRefused && error.code !== ERROR_CODES.catalogBroken) return null;
  return typeof error.body === "object" && error.body !== null ? (error.body as CatalogRefusedBody) : null;
};
