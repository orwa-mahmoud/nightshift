import { type Catalog, type CatalogScope, CATALOG_SCOPES } from "@contracts/catalogs";
import { useState } from "react";
import { useCatalogs } from "./api";
import { useChosenProject } from "./ProjectSelect";
import type { CatalogPlace } from "./scopes";

/** Who a change to an entry is for, as the person answers it, and where that writes. */
export interface Keeping {
  readonly scope: CatalogScope;
  readonly setScope: (scope: CatalogScope) => void;
  /** The project it is kept for when it is for one only. */
  readonly chosen: ReturnType<typeof useChosenProject>;
  /** The page's own place, which names the project when it is a project's. */
  readonly page: CatalogPlace;
  /** Where the change is sent: the project it is for, or the page's own place. */
  readonly place: CatalogPlace;
  /** The catalog as that place reads it; undefined until it is read. */
  readonly catalog: Catalog | undefined;
  /** Whether it can be written: a change for one project needs that project, and what it holds already. */
  readonly ready: boolean;
}

/** Asks who a change to `catalog` is for, starting from `first`: every project of the person, or one. */
export const useKeeping = (page: CatalogPlace, catalog: Catalog, first: CatalogScope): Keeping => {
  const [scope, setScope] = useState<CatalogScope>(first);
  const chosen = useChosenProject(page);
  const forOne = scope === CATALOG_SCOPES.team;
  const elsewhere = forOne && page === null;
  const read = useCatalogs(chosen.projectId, elsewhere && chosen.projectId !== null);
  const there = elsewhere ? read.data?.catalogs.find((each) => each.name === catalog.name) : catalog;
  return { scope, setScope, chosen, page, place: elsewhere ? chosen.projectId : page, catalog: there, ready: !elsewhere || (chosen.projectId !== null && there !== undefined) };
};
