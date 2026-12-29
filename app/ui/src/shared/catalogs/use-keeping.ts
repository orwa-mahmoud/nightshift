import type { CatalogScope } from "@contracts/catalogs";
import { useState } from "react";
import { type CatalogPlace, DEFAULT_SCOPE } from "./scopes";

/** Who a change to an entry is for, as the person answers it. */
export interface Keeping {
  readonly scope: CatalogScope;
  readonly setScope: (scope: CatalogScope) => void;
  /** Whether there is anything to answer: on the page every project shares, a change is for all of them. */
  readonly asks: boolean;
}

/** Asks who a change made in a project is for, starting from `first`: every project of the person, or this one only. */
export const useKeeping = (place: CatalogPlace, first: CatalogScope): Keeping => {
  const [chosen, setChosen] = useState<CatalogScope>(first);
  const asks = place !== null;
  return { scope: asks ? chosen : DEFAULT_SCOPE, setScope: setChosen, asks };
};
