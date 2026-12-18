/**
 * React keys for a list whose items carry no id of their own: each item's text, numbered only when
 * an earlier item has the same text. A list that only grows keeps every key it already gave.
 */
export const withKeys = <T>(items: readonly T[], textOf: (item: T) => string): { readonly key: string; readonly item: T }[] => {
  const seen = new Map<string, number>();
  return items.map((item) => {
    const text = textOf(item);
    const earlier = seen.get(text) ?? 0;
    seen.set(text, earlier + 1);
    return { key: earlier === 0 ? text : `${text}#${String(earlier)}`, item };
  });
};
