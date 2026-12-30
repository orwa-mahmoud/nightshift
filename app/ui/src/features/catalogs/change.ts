import { type Catalog, type CatalogChange, type CatalogEntry, type CatalogGroup, type CatalogScope, type CatalogSource, CATALOG_ACTIONS, CATALOG_SCOPES, CATALOG_SOURCES, PROFILE_PICKS, PROFILES_CATALOG } from "@contracts/catalogs";
import type { NAMESPACES } from "@core/constants";
import { DEFAULT_SCOPE, scopeOf } from "@shared/catalogs/scopes";
import type { TFunction } from "i18next";
import { folderTitle, joinKey } from "./tree";

/** A change the page asks about before making it. */
export type Ask =
  | { readonly kind: "newFolder"; readonly inside: string }
  | { readonly kind: "newEntry"; readonly inside: string }
  | { readonly kind: "moveEntry"; readonly entry: CatalogEntry; readonly scope: CatalogScope }
  | { readonly kind: "moveFolder"; readonly group: CatalogGroup; readonly scope: CatalogScope }
  | { readonly kind: "copy"; readonly entry: CatalogEntry }
  | { readonly kind: "use"; readonly entry: CatalogEntry }
  | { readonly kind: "deleteEntry"; readonly entry: CatalogEntry }
  | { readonly kind: "deleteFolder"; readonly group: CatalogGroup; readonly scope: CatalogScope };

/** The value the folder picker uses for the catalog's top level, which has no key of its own. */
export const TOP = "/";

/** The names a catalog keeps for itself: a folder's own entry, and the file that names the folder. */
export const KEPT_NAMES: ReadonlySet<string> = new Set(["general", "readme"]);

/** The questions that put a thing in a folder under a short name, and of those the ones that give it a title or move it. */
export const PLACES: ReadonlySet<Ask["kind"]> = new Set(["newFolder", "newEntry", "moveEntry", "moveFolder", "copy"]);
export const TITLES: ReadonlySet<Ask["kind"]> = new Set(["newFolder", "newEntry", "copy"]);
export const MOVES: ReadonlySet<Ask["kind"]> = new Set(["moveEntry", "moveFolder"]);

export const subjectKey = (ask: Ask): string => {
  switch (ask.kind) {
    case "newFolder":
    case "newEntry":
      return joinKey(ask.inside, "");
    case "moveFolder":
    case "deleteFolder":
      return ask.group.key;
    default:
      return ask.entry.key;
  }
};

/** The page's translate function, typed to its namespace. */
type CatalogsT = TFunction<typeof NAMESPACES.catalogs>;

/** What the person filled in the dialog, which the change is made from. */
interface Answers {
  readonly scope: CatalogScope;
  readonly key: string;
  readonly target: string;
  readonly title: string;
  readonly groupDescription: string;
  readonly plan: string;
  readonly shipped: boolean;
}

/** The dialog's title for the change it asks about. */
export const titleOf = (t: CatalogsT, ask: Ask, shipped: boolean): string => {
  switch (ask.kind) {
    case "newFolder":
      return t("dialog.newFolder");
    case "newEntry":
      return t("dialog.newEntry");
    case "moveEntry":
      return t("dialog.moveEntry", { title: ask.entry.title });
    case "moveFolder":
      return t("dialog.moveFolder", { title: ask.group.title });
    case "copy":
      return t("dialog.copyEntry", { title: ask.entry.title });
    case "use":
      return t("dialog.useEntry", { title: ask.entry.title });
    case "deleteEntry":
      if (givesBack(ask)) return t("dialog.giveBack", { title: ask.entry.title });
      return t(shipped ? "dialog.deleteShipped" : "dialog.deleteEntry", { title: ask.entry.title });
    case "deleteFolder":
      return t("dialog.deleteFolder", { title: ask.group.title });
  }
};

/** The change the dialog sends for `ask`, from what the person filled in. */
export const changeOf = (ask: Ask, { scope, key, target, title, groupDescription, plan, shipped }: Answers): CatalogChange => {
  switch (ask.kind) {
    case "newFolder":
      return { action: CATALOG_ACTIONS.folder, scope, key: target, title: title.trim(), description: groupDescription.trim() };
    case "newEntry":
      return { action: CATALOG_ACTIONS.create, scope, key: target, title: title.trim() };
    case "moveEntry":
      return { action: CATALOG_ACTIONS.move, scope: ask.scope, key, to: target };
    case "moveFolder":
      return { action: CATALOG_ACTIONS.move, scope: ask.scope, key, to: target, folder: true };
    case "copy":
      return { action: CATALOG_ACTIONS.copy, scope, key, to: target, title: title.trim() };
    case "use":
      return { action: CATALOG_ACTIONS.use, scope: CATALOG_SCOPES.team, key, plan: plan.trim() };
    case "deleteEntry":
      // An entry that comes with Nightshift is not the page's to delete: it is hidden for the team.
      return shipped ? { action: CATALOG_ACTIONS.hide, scope: DEFAULT_SCOPE, key } : { action: CATALOG_ACTIONS.remove, scope: scopeOf(ask.entry.source) ?? CATALOG_SCOPES.team, key };
    case "deleteFolder":
      return { action: CATALOG_ACTIONS.remove, scope: ask.scope, key, folder: true };
  }
};

/** The folders a thing can go into: the top level, then every folder but the moved folder and those inside it. */
export const foldersFor = (t: CatalogsT, catalog: Catalog, ask: Ask, key: string): { value: string; label: string }[] => [
  { value: TOP, label: t("topLevel") },
  ...catalog.groups.filter((group) => ask.kind !== "moveFolder" || !(group.key === key || group.key.startsWith(`${key}/`))).map((group) => ({ value: group.key, label: folderTitle(catalog, group.key) })),
];

/** Whether `ask` takes a project's own version away from an entry the other projects read too, which gives the project that one again. */
export const givesBack = (ask: Ask): boolean => ask.kind === "deleteEntry" && scopeOf(ask.entry.source) === CATALOG_SCOPES.team && ask.entry.replaced.some((source) => source !== CATALOG_SOURCES.team);

/** The confirm button's words: what it does. An entry that comes with Nightshift is hidden, not deleted. */
export const confirmLabelOf = (t: CatalogsT, ask: Ask, shipped: boolean): string => {
  if (shipped) return t("dialog.hideInstead");
  return givesBack(ask) ? t("entry.giveBack") : t(`dialog.confirm.${ask.kind}`);
};

/** The titles of the profiles that name what `ask` takes from its place, when nothing answers there afterwards. */
export const profilesLeftWithout = (catalogs: readonly Catalog[], catalog: Catalog, ask: Ask, shipped: boolean): readonly string[] => {
  const pick = PROFILE_PICKS.find((each) => each.catalog === catalog.name);
  const leaves = ask.kind === "moveFolder" || ((ask.kind === "moveEntry" || (ask.kind === "deleteEntry" && !shipped)) && ask.entry.replaced.length === 0);
  if (pick === undefined || !leaves) return [];
  const key = subjectKey(ask);
  const isTaken = (named: string) => named === key || (ask.kind === "moveFolder" && named.startsWith(`${key}/`));
  const profiles = catalogs.find((each) => each.name === PROFILES_CATALOG)?.entries ?? [];
  return profiles.filter((profile) => profile.facts.some((fact) => fact.name === pick.fact && isTaken(fact.value))).map((profile) => profile.title);
};

/** Whether the catalog `scope` writes to holds an entry, or for a folder a folder, at `key` already. */
export const isTaken = (catalog: Catalog, scope: CatalogScope, key: string, folder: boolean): boolean => {
  const isIn = (sources: readonly CatalogSource[]) => sources.some((source) => scopeOf(source) === scope);
  return folder ? catalog.groups.some((group) => group.key === key && isIn(group.heldBy)) : catalog.entries.some((entry) => entry.key === key && isIn([entry.source, ...entry.replaced]));
};

/** How many entries the folder to delete still holds in the catalog it is deleted from. */
export const heldIn = (catalog: Catalog, ask: Ask): number =>
  ask.kind === "deleteFolder"
    ? catalog.entries.filter((entry) => entry.key.startsWith(`${ask.group.key}/`) && [entry.source, ...entry.replaced].some((source) => scopeOf(source) === ask.scope)).length
    : 0;

/** What the person filled in to place a thing: its short name, with whether that name can stand, its title, and what a folder to delete still holds. */
interface Placed {
  readonly short: string;
  readonly isRefused: boolean;
  readonly title: string;
  readonly held: number;
}

/** Whether a change that puts nothing in a plan has all it needs. */
export const isComplete = (ask: Ask, { short, isRefused, title, held }: Placed): boolean => {
  const isPlaced = !PLACES.has(ask.kind) || (short !== "" && !isRefused);
  const isTitled = !TITLES.has(ask.kind) || title.trim() !== "";
  return isPlaced && isTitled && held === 0;
};
