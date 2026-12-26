import type { SortDirection } from "@adapttable/react/features";
import { useState } from "react";
import { reversed, SORT_ASCENDING, type SortValue, sortedBy } from "./row-order";

/** What a table is sorted by, and which way. */
export interface RowOrder<TColumn extends string> {
  readonly column: TColumn;
  readonly direction: SortDirection;
}

/** One column's head: which way the table is sorted by it now, null when it is not, and what a press does. */
export interface SortedHead {
  readonly direction: SortDirection | null;
  readonly onPress: () => void;
}

/**
 * The rows of a table the app draws itself, sorted from its heads as every other list is: a press
 * sorts by that column and another turns the order round. Until one is pressed the rows keep the
 * order they come in, which `first` names when a column gives it.
 */
export const useRowOrder = <TRow, TColumn extends string>(rows: readonly TRow[], values: Readonly<Record<TColumn, (row: TRow) => SortValue>>, first?: RowOrder<TColumn>) => {
  const [chosen, setChosen] = useState<RowOrder<TColumn> | null>(null);
  const order = chosen ?? first ?? null;
  const head = (column: TColumn): SortedHead => {
    const direction = order?.column === column ? order.direction : null;
    return { direction, onPress: () => { setChosen({ column, direction: direction === null ? SORT_ASCENDING : reversed(direction) }); } };
  };
  return { rows: chosen === null ? rows : sortedBy(rows, values[chosen.column], chosen.direction), order, head };
};
