/** One filter that narrows a list now, in the words a person set it with. */
export interface ActiveFilter {
  readonly id: string;
  /** What it filters by, such as "State". */
  readonly name: string;
  /** What it leaves in the list, such as "Open". */
  readonly value: string;
  /** Lets go of this one alone; left out for a choice the page always needs. */
  readonly remove?: () => void;
}

/** What narrows a list now, the filter its page starts with among them, and the way to let go of all of it. */
export interface ListFilters {
  readonly active: readonly ActiveFilter[];
  /** Shows everything, and changes neither the order, the grouping nor the layout; left out while there is nothing to let go of. */
  readonly clear?: (() => void) | undefined;
}

/** The filter a value sets, or none while it is empty. */
export const activeWhen = (isSet: boolean, filter: () => ActiveFilter): readonly ActiveFilter[] => (isSet ? [filter()] : []);
