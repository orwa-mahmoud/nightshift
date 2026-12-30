import { type Catalog, PROFILE_PICKS } from "@contracts/catalogs";
import type { Choice } from "../ui/choices";

/** What a profile can pick for one of its facts: the entries of that fact's catalog, by title; null for a fact that picks none. */
export const pickOptions = (catalogs: readonly Catalog[], fact: string): readonly Choice[] | null => {
  const pick = PROFILE_PICKS.find((each) => each.fact === fact);
  if (pick === undefined) return null;
  return (catalogs.find((catalog) => catalog.name === pick.catalog)?.entries ?? []).map((entry) => ({ value: entry.key, label: entry.title }));
};
