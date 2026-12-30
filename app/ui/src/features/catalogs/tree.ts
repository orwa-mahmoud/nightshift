import { type Catalog, type CatalogEntry, type CatalogGroup, type CatalogSource, CATALOG_SCOPES } from "@contracts/catalogs";
import { fileNameOf, folderOf } from "@core/path-names";

/** One folder of a catalog as the page shows it: its own entry first, then its entries and its folders. */
export interface FolderNode {
  /** The folder's key; empty for the catalog's top level. */
  readonly key: string;
  readonly group: CatalogGroup | null;
  readonly entries: readonly CatalogEntry[];
  readonly folders: readonly FolderNode[];
}

export interface TreeFilter {
  /** Words to find in a key, a title, a description, when to use it, or a fact. */
  readonly text: string;
  /** The sources to show; empty shows every source. */
  readonly sources: readonly CatalogSource[];
  /** Whether entries hidden for the team or for the person still show. */
  readonly showHidden: boolean;
  /** Only what the open project keeps for itself: its own entries, those its rules bring, and those it hides. */
  readonly ownOnly?: boolean;
}

/** The filter that leaves nothing out. */
export const EVERY_ENTRY: TreeFilter = { text: "", sources: [], showHidden: true };

/** Whether a catalog holds an entry or a folder that is hidden for the team or for the person. */
export const holdsHidden = ({ entries, groups }: Catalog): boolean => [...entries, ...groups].some((each) => each.hiddenFor.length > 0);

/** Whether an entry is as it is for the open project alone: kept in it, brought by its rules, or hidden there. */
export const isProjects = (entry: CatalogEntry): boolean => !entry.forAll || entry.hiddenFor.includes(CATALOG_SCOPES.team);

/** The key of the folder above `key`; empty at the top level. */
export const parentOf = (key: string): string => folderOf(key);

/** The last part of a key: the entry's or the folder's own name. */
export const leafOf = (key: string): string => fileNameOf(key);

/** A key from the folder it is in and its own name. */
export const joinKey = (folder: string, name: string): string => (folder === "" ? name : `${folder}/${name}`);

/** A folder as a person reads it: the titles of the folders down to it. */
export const folderTitle = (catalog: Catalog, key: string): string => {
  const parts = key.split("/");
  return parts.map((part, at) => catalog.groups.find((group) => group.key === parts.slice(0, at + 1).join("/"))?.title ?? part).join(" / ");
};

const words = (text: string): readonly string[] => text.toLowerCase().split(/\s+/).filter((word) => word !== "");

const holds = (haystack: readonly string[], needles: readonly string[]): boolean => {
  const all = haystack.join("\n").toLowerCase();
  return needles.every((needle) => all.includes(needle));
};

const entryMatches = (entry: CatalogEntry, needles: readonly string[]): boolean =>
  holds([entry.key, entry.title, entry.description, entry.when, ...entry.facts.map((fact) => `${fact.name} ${fact.value}`)], needles);

const groupMatches = (group: CatalogGroup, needles: readonly string[]): boolean => holds([group.key, group.title, group.description], needles);

/** Whether `key` is `folder` or lies under it. */
const isUnder = (key: string, folder: string): boolean => folder === "" || key === folder || key.startsWith(`${folder}/`);

/**
 * The catalog as the folders the page draws, after the filter. A search looks at every level: an
 * entry shows when it matches, and so does every entry of a folder whose own name or words match.
 * A folder with nothing left to show is left out while anything is being filtered.
 */
export const buildTree = (catalog: Catalog, filter: TreeFilter): FolderNode => {
  const needles = words(filter.text);
  const ownOnly = filter.ownOnly === true;
  const filtering = needles.length > 0 || filter.sources.length > 0 || ownOnly;
  const matchedFolders = needles.length === 0 ? [] : catalog.groups.filter((group) => groupMatches(group, needles)).map((group) => group.key);
  const shown = catalog.entries.filter((entry) => {
    if (ownOnly && !isProjects(entry)) return false;
    if (!filter.showHidden && !ownOnly && entry.hiddenFor.length > 0) return false;
    if (filter.sources.length > 0 && !filter.sources.includes(entry.source)) return false;
    return needles.length === 0 || entryMatches(entry, needles) || matchedFolders.some((folder) => isUnder(entry.key, folder));
  });
  const groupKeys = new Set(catalog.groups.map((group) => group.key));
  /** An entry sits in the folder of its own name when there is one (its general file), else in the folder above. */
  const homeOf = (entry: CatalogEntry): string => (groupKeys.has(entry.key) ? entry.key : parentOf(entry.key));
  const node = (key: string): FolderNode => {
    const group = catalog.groups.find((candidate) => candidate.key === key) ?? null;
    const own = shown.filter((entry) => homeOf(entry) === key);
    const folders = catalog.groups
      .filter((candidate) => parentOf(candidate.key) === key && candidate.key !== key)
      .filter((candidate) => filter.showHidden || ownOnly || candidate.hiddenFor.length === 0)
      .map((candidate) => node(candidate.key))
      .filter((child) => !filtering || child.entries.length > 0 || child.folders.length > 0);
    return { key, group, entries: [...own.filter((entry) => entry.key === key), ...own.filter((entry) => entry.key !== key)], folders };
  };
  return node("");
};

/** Every entry under a folder, in the order the page draws them. */
export const entriesUnder = (folder: FolderNode): readonly CatalogEntry[] => [...folder.entries, ...folder.folders.flatMap(entriesUnder)];
