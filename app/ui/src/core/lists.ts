/** Whether two lists hold the same values in the same order. */
export const sameList = (left: readonly string[], right: readonly string[]): boolean => left.length === right.length && left.every((value, index) => value === right[index]);

/** `ids` with `id` in it, last, when `on`, else without it. */
export const toggled = (ids: readonly string[], id: string, on: boolean): string[] => (on ? [...ids.filter((candidate) => candidate !== id), id] : ids.filter((candidate) => candidate !== id));

/** `ids` without those in `gone`. */
export const without = (ids: readonly string[], gone: readonly string[]): string[] => ids.filter((id) => !gone.includes(id));

/** Whether two plain values say the same, field by field. */
export const sameValue = (left: unknown, right: unknown): boolean => JSON.stringify(left) === JSON.stringify(right);
