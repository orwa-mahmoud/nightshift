import { CHECK_TIMES, type ShiftChecks } from "@contracts/plans";

const COUNTED = [
  { kind: CHECK_TIMES.items, said: /^after every (\d+) items$/ },
  { kind: CHECK_TIMES.minutes, said: /^every (\d+) minutes$/ },
] as const;

/** When the checks run, in the words a profile holds. */
export const cadenceWords = ({ kind, count }: ShiftChecks): string => {
  switch (kind) {
    case CHECK_TIMES.never:
      return "never";
    case CHECK_TIMES.end:
      return "once, at the end";
    case CHECK_TIMES.item:
      return "after each item";
    case CHECK_TIMES.items:
      return `after every ${String(count ?? 1)} items`;
    case CHECK_TIMES.minutes:
      return `every ${String(count ?? 1)} minutes`;
  }
};

/** When the checks run, from the words a profile holds; null for words that say no such time. */
export const cadenceOf = (words: string): ShiftChecks | null => {
  for (const { kind, said } of COUNTED) {
    const count = said.exec(words)?.[1];
    if (count !== undefined) return { kind, count: Number(count) };
  }
  return Object.values(CHECK_TIMES).map((kind) => ({ kind, count: null })).find((checks) => cadenceWords(checks) === words) ?? null;
};
