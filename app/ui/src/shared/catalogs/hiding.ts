import type { Catalog, CatalogEntry, CatalogScope } from "@contracts/catalogs";

/** What hides `entry` for `scope`: the outermost hidden folder it is in, by key, or the entry itself. Showing that key again undoes it. */
export const hidingKey = (catalog: Catalog, entry: CatalogEntry, scope: CatalogScope): string =>
  catalog.groups
    .filter((group) => group.hiddenFor.includes(scope) && entry.key.startsWith(`${group.key}/`))
    .map((group) => group.key)
    .sort((a, b) => a.length - b.length)[0] ?? entry.key;
