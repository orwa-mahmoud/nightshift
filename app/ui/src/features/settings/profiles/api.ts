import { CATALOG_ACTIONS, CATALOG_SCOPES, CATALOGS_PATHS, PROFILES_CATALOG, type CatalogChange, type CatalogEntry, type ProfileChoice, type ProfileUse, type ProfileUsesResponse } from "@contracts/catalogs";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { changeCatalog, readCatalogEntry, refreshCatalogs } from "@shared/catalogs/api";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

export const useProfileUses = () =>
  useQuery({ queryKey: QUERY_KEYS.profileUses, queryFn: ({ signal }) => getJson<ProfileUsesResponse>(CATALOGS_PATHS.profileUses, signal) });

/** A change to the person's own profiles, or a project's choice; every catalog read is fetched again after it, failed or not, since a change of two steps may stop between them. */
export const useProfileChange = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (run: () => Promise<unknown>) => run(),
    onSettled: () => refreshCatalogs(queryClient),
  });
};

/** One change to the profiles every project reads. */
export const changeProfiles = (change: Omit<CatalogChange, "scope">) => changeCatalog(null, PROFILES_CATALOG, { scope: CATALOG_SCOPES.person, ...change });

/** Saves the person's profile at `key` with its heading and the facts given, on the text its file holds now. */
export const saveProfile = async (key: string, title: string, description: string, facts: Readonly<Record<string, string>> = {}) => {
  const { text } = await readCatalogEntry(null, PROFILES_CATALOG, key);
  return changeProfiles({ action: CATALOG_ACTIONS.save, key, title, description, facts, text });
};

/** Chooses the profile a project uses; null for none. */
export const chooseFor = (projectId: string, profile: string | null) =>
  sendJson<ProfileChoice>(fillPath(CATALOGS_PATHS.projectProfile, { projectId }), "POST", { profile } satisfies ProfileChoice);

/** Whether the project uses the person's or the shipped profile at `key`, and not one of its own there. */
export const usesProfile = (project: ProfileUse, key: string): boolean => project.profile === key && !project.own.includes(key);

/** Deletes the person's profile. The projects that use it choose none again, unless a shipped one answers at the same key. */
export const deleteProfile = async (entry: Pick<CatalogEntry, "key" | "replaced">, users: readonly ProfileUse[]) => {
  await changeProfiles({ action: CATALOG_ACTIONS.remove, key: entry.key });
  if (entry.replaced.length === 0) await Promise.all(users.map((project) => chooseFor(project.id, null)));
};
