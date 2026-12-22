import type { Catalog, CatalogScope } from "@contracts/catalogs";

/** What hides the entry or folder at `key` for `scope`: the outermost hidden folder it is in, by key, or itself. Showing that key again undoes it. */
export const hidingKey = (catalog: Catalog, key: string, scope: CatalogScope): string =>
  catalog.groups
    .filter((group) => group.hiddenFor.includes(scope) && key.startsWith(`${group.key}/`))
    .map((group) => group.key)
    .sort((a, b) => a.length - b.length)[0] ?? key;

/** What a button does for the entry or folder at `key`: hide it, show it again, or show the folder at `hiding` that hides it. */
export const hidingStep = (isHidden: boolean, hiding: string, key: string): "hide" | "show" | "showFolder" => {
  if (!isHidden) return "hide";
  return hiding === key ? "show" : "showFolder";
};
