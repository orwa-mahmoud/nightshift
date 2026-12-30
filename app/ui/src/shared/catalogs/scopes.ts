import type { CatalogScope, CatalogSource } from "@contracts/catalogs";
import { CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";

const WRITABLE_SCOPES: Readonly<Record<CatalogSource, CatalogScope | null>> = {
  [CATALOG_SOURCES.shipped]: null,
  [CATALOG_SOURCES.team]: CATALOG_SCOPES.team,
  [CATALOG_SOURCES.person]: CATALOG_SCOPES.person,
  [CATALOG_SOURCES.folder]: null,
};

/** The scope that owns an entry or a folder from `source`; null for a shipped or configured one, which the page cannot write. */
export const scopeOf = (source: CatalogSource): CatalogScope | null => WRITABLE_SCOPES[source];

/**
 * Whose catalogs a page reads: a project's id, with the entries kept for that project only, or null
 * for the ones every project reads, shipped and the person's own.
 */
export type CatalogPlace = string | null;

/** The folder a new entry or a change is written to unless the person picks another: their own, read by every project. */
export const DEFAULT_SCOPE: CatalogScope = CATALOG_SCOPES.person;

/** The folders a place can write: the person's own everywhere, and a project's own folder when a project is named. */
export const scopesFor = (place: CatalogPlace): readonly CatalogScope[] => (place === null ? [CATALOG_SCOPES.person] : Object.values(CATALOG_SCOPES));
