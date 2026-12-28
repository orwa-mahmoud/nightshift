import { CATALOG_ACTIONS, CATALOG_SCOPES, CATALOG_SOURCES, type Catalog, type CatalogEntryDetail } from "@contracts/catalogs";
import type { ProjectSummary } from "@contracts/projects";
import { SHARING_CHOICES } from "@contracts/sharing";
import { QUERY_KEYS } from "@core/constants";
import { catalogsQuery, changeCatalog, readCatalogEntry, refreshCatalogs } from "@shared/catalogs/api";
import { scopeOf } from "@shared/catalogs/scopes";
import { readSharing } from "@shared/sharing/api";
import { type QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

/** The kind of record the project's own catalog entries are, in what a project shares through Git. */
const CATALOGS_CATEGORY = "catalogs";

/** An entry a project keeps for itself. */
export interface ProjectEntry {
  readonly project: string;
  readonly catalog: string;
  readonly key: string;
  readonly title: string;
  readonly location: string;
  /** Everything the entry says, to compare it with another and to write it elsewhere. */
  readonly detail: CatalogEntryDetail;
  /** The project's repository brings it to the people who work on it. */
  readonly forTeam: boolean;
}

/** Copies one set for every project makes unneeded. */
export interface Copies {
  /** The entry every project reads says it already; otherwise it is written there first, once. */
  readonly isCommon: boolean;
  readonly entries: readonly ProjectEntry[];
}

/** What the projects keep for themselves: how many entries each, and the ones that are only copies. */
export interface ProjectEntries {
  readonly byProject: ReadonlyMap<string, number>;
  readonly copies: readonly Copies[];
}

const says = ({ text }: CatalogEntryDetail): string => text.trim();

const grouped = <Value>(values: readonly Value[], keyOf: (value: Value) => string): readonly (readonly Value[])[] => {
  const groups = new Map<string, Value[]>();
  for (const value of values) {
    const key = keyOf(value);
    groups.set(key, [...(groups.get(key) ?? []), value]);
  }
  return [...groups.values()];
};

/**
 * The entries of `held` that are only copies: ones that say what the entry every project reads says,
 * and ones that say the same in several projects while the person has no entry of their own there.
 * An entry that differs is a project's own wording, and is never among them.
 */
export const copiesAmong = (held: readonly ProjectEntry[], common: (catalog: string, key: string) => CatalogEntryDetail | undefined): readonly Copies[] =>
  grouped(held, ({ catalog, key }) => JSON.stringify([catalog, key])).flatMap((sameKey): readonly Copies[] => {
    const [first] = sameKey;
    if (first === undefined) return [];
    const everywhere = common(first.catalog, first.key);
    const isAsCommon = ({ detail }: ProjectEntry): boolean => everywhere !== undefined && says(detail) === says(everywhere);
    const asCommon = sameKey.filter(isAsCommon);
    const others = sameKey.filter((entry) => !isAsCommon(entry));
    // The person's own words for every project are never written over.
    const isFree = everywhere?.entry.source !== CATALOG_SOURCES.person;
    const gathered = isFree ? grouped(others, ({ detail }) => says(detail)).filter((same) => same.length > 1) : [];
    // Two sets of different words cannot both become the one entry every project reads.
    const only = gathered.length === 1 ? gathered : [];
    return [...(asCommon.length === 0 ? [] : [{ isCommon: true, entries: asCommon }]), ...only.map((entries) => ({ isCommon: false, entries }))];
  });

const isTeams = async (projectId: string): Promise<boolean> => {
  const { repository, categories } = await readSharing(projectId);
  return repository !== null && categories.some(({ category, choice }) => category === CATALOGS_CATEGORY && choice === SHARING_CHOICES.shared);
};

const heldBy = async (queryClient: QueryClient, { id }: ProjectSummary): Promise<readonly ProjectEntry[]> => {
  const { catalogs } = await queryClient.query(catalogsQuery(id));
  const own = catalogs.flatMap((catalog) => catalog.entries.filter(({ source }) => scopeOf(source) === CATALOG_SCOPES.team).map((entry) => ({ catalog: catalog.name, entry })));
  if (own.length === 0) return [];
  const forTeam = await isTeams(id);
  return Promise.all(own.map(async ({ catalog, entry: { key, title, location } }) => ({ project: id, catalog, key, title, location, forTeam, detail: await readCatalogEntry(id, catalog, key) })));
};

const read = async (queryClient: QueryClient, projects: readonly ProjectSummary[]): Promise<ProjectEntries> => {
  const held = (await Promise.all(projects.map((project) => heldBy(queryClient, project)))).flat();
  const byProject = new Map(projects.map(({ id }) => [id, held.filter(({ project }) => project === id).length]));
  if (held.length === 0) return { byProject, copies: [] };
  const { catalogs } = await queryClient.query(catalogsQuery(null));
  const isCommon = ({ catalog, key }: Pick<ProjectEntry, "catalog" | "key">): boolean => catalogs.some((each: Catalog) => each.name === catalog && each.entries.some((entry) => entry.key === key));
  const wanted = grouped(held.filter(isCommon), ({ catalog, key }) => JSON.stringify([catalog, key])).flatMap(([one]) => (one === undefined ? [] : [one]));
  const common = await Promise.all(wanted.map(({ catalog, key }) => readCatalogEntry(null, catalog, key)));
  return { byProject, copies: copiesAmong(held, (catalog, key) => common.find((detail) => detail.catalog === catalog && detail.entry.key === key)) };
};

/** What the ready `projects` keep for themselves. It only reads. */
export const useProjectEntries = (projects: readonly ProjectSummary[]) => {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: [...QUERY_KEYS.projectEntries, ...projects.map(({ id }) => id)],
    queryFn: () => read(queryClient, projects),
    enabled: projects.length > 0,
  });
};

/** Takes the chosen copies out of their projects. One no other place holds yet is first written once for every project. */
export const useCleanCopies = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (chosen: readonly Copies[]) => {
      for (const { isCommon, entries } of chosen) {
        const [first] = entries;
        if (first === undefined) continue;
        if (!isCommon) {
          const { text, entry } = first.detail;
          await changeCatalog(null, first.catalog, { action: CATALOG_ACTIONS.save, scope: CATALOG_SCOPES.person, key: first.key, title: entry.title, description: entry.description, facts: {}, text });
        }
        for (const { project, catalog, key, detail } of entries) {
          // One that changed since it was listed is no copy any more.
          const now = await readCatalogEntry(project, catalog, key);
          if (now.text === detail.text) await changeCatalog(project, catalog, { action: CATALOG_ACTIONS.remove, scope: CATALOG_SCOPES.team, key });
        }
      }
    },
    // It may have stopped part way, so the catalogs are read again whatever came of it.
    onSettled: () => refreshCatalogs(queryClient),
  });
};
