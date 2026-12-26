import type { SortDirection } from "@adapttable/react/features";

export const SORT_ASCENDING: SortDirection = "asc";
export const SORT_DESCENDING: SortDirection = "desc";

export const reversed = (direction: SortDirection): SortDirection => (direction === SORT_ASCENDING ? SORT_DESCENDING : SORT_ASCENDING);

/** What a row is sorted by; nothing for a row that has no such value, which comes last whichever way. */
export type SortValue = string | number | null | undefined;

/** The rows in the order of a value, as every table of the app compares them; rows of one value keep their places. */
export const sortedBy = <TRow,>(rows: readonly TRow[], valueOf: (row: TRow) => SortValue, direction: SortDirection): TRow[] =>
  rows.toSorted((left, right) => {
    const [one, other] = [valueOf(left) ?? null, valueOf(right) ?? null];
    if (one === null || other === null) return Number(one === null) - Number(other === null);
    const order = typeof one === "number" && typeof other === "number" ? one - other : String(one).localeCompare(String(other));
    return direction === SORT_ASCENDING ? order : -order;
  });
