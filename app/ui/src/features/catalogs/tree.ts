import type { Catalog, CatalogEntry, CatalogGroup, CatalogScope, CatalogSource } from "@contracts/catalogs";
import { CATALOG_SCOPES, CATALOG_SOURCES } from "@contracts/catalogs";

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
}

export const NO_FILTER: TreeFilter = { text: "", sources: [], showHidden: false };

/** The key of the folder above `key`; empty at the top level. */
export const parentOf = (key: string): string => (key.includes("/") ? key.slice(0, key.lastIndexOf("/")) : "");

/** The last part of a key: the entry's or the folder's own name. */
export const leafOf = (key: string): string => key.slice(key.lastIndexOf("/") + 1);

/** A key from the folder it is in and its own name. */
export const joinKey = (folder: string, name: string): string => (folder === "" ? name : `${folder}/${name}`);

/** The short name a title gives: its letters without accents, and its digits, in lowercase words joined by hyphens. Empty for a title in another script. */
export const shortNameOf = (title: string): string =>
  title
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");

/** A folder as a person reads it: the titles of the folders down to it. */
export const folderTitle = (catalog: Catalog, key: string): string => {
  const parts = key.split("/");
  return parts.map((part, at) => catalog.groups.find((group) => group.key === parts.slice(0, at + 1).join("/"))?.title ?? part).join(" / ");
};

const WRITABLE_SCOPES: Readonly<Record<CatalogSource, CatalogScope | null>> = {
  [CATALOG_SOURCES.shipped]: null,
  [CATALOG_SOURCES.team]: CATALOG_SCOPES.team,
  [CATALOG_SOURCES.person]: CATALOG_SCOPES.person,
  [CATALOG_SOURCES.folder]: null,
};

/** The scope that owns an entry or a folder from `source`; null for a shipped or configured one, which the page cannot write. */
export const scopeOf = (source: CatalogSource): CatalogScope | null => WRITABLE_SCOPES[source];

/**
 * Whose catalogs a page reads: a project's id, with its team's entries, or null for the ones every
 * project reads, shipped and the person's own.
 */
export type CatalogPlace = string | null;

/** The folder a new entry or a change is written to unless the person picks another: their own, read by every project. */
export const DEFAULT_SCOPE: CatalogScope = CATALOG_SCOPES.person;

/** The folders a place can write: the person's own everywhere, and a project's team folder when a project is named. */
export const scopesFor = (place: CatalogPlace): readonly CatalogScope[] => (place === null ? [CATALOG_SCOPES.person] : Object.values(CATALOG_SCOPES));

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
  const filtering = needles.length > 0 || filter.sources.length > 0;
  const matchedFolders = needles.length === 0 ? [] : catalog.groups.filter((group) => groupMatches(group, needles)).map((group) => group.key);
  const shown = catalog.entries.filter((entry) => {
    if (!filter.showHidden && entry.hiddenFor.length > 0) return false;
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
      .filter((candidate) => filter.showHidden || candidate.hiddenFor.length === 0)
      .map((candidate) => node(candidate.key))
      .filter((child) => !filtering || child.entries.length > 0 || child.folders.length > 0);
    return { key, group, entries: [...own.filter((entry) => entry.key === key), ...own.filter((entry) => entry.key !== key)], folders };
  };
  return node("");
};

/** Every entry under a folder, in the order the page draws them. */
export const entriesUnder = (folder: FolderNode): readonly CatalogEntry[] => [...folder.entries, ...folder.folders.flatMap(entriesUnder)];

/** The folder of the tree with `key`, when the tree still shows it. */
export const findFolder = (root: FolderNode, key: string): FolderNode | null => {
  if (root.key === key) return root;
  for (const child of root.folders) {
    const found = findFolder(child, key);
    if (found !== null) return found;
  }
  return null;
};

/** An entry's text as a form edits it: the heading's own line apart from everything around it. */
export interface SplitText {
  readonly before: string;
  readonly after: string;
}

/** The text around an entry's heading line; a text with no heading is all `after`. */
export const splitHeading = (text: string): SplitText => {
  const lines = text.split("\n");
  const at = lines.findIndex((line) => line.startsWith("# "));
  if (at < 0) return { before: "", after: text };
  return { before: lines.slice(0, at).join("\n"), after: lines.slice(at + 1).join("\n") };
};

/** The entry's whole text again, with a heading line the save fills from the form's title. */
export const joinHeading = (split: SplitText, title: string): string => [...(split.before === "" ? [] : [split.before]), `# ${title}`, split.after].join("\n");
