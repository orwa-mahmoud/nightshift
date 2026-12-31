/** A part of a contract as it was and as it became: a section by its heading, or what stands above them. */
export interface ChangedPart {
  /** Null for what stands above the first section, and for a text that has none. */
  readonly heading: string | null;
  readonly before: string;
  readonly after: string;
}

const FENCE = /^\s*(```|~~~)/;
const HEADING = /^## +(\S.*)$/;

/** The text under each heading of a contract, and what stands above the first. */
const partsOf = (text: string): ReadonlyMap<string | null, string> => {
  const parts = new Map<string | null, string>();
  let heading: string | null = null;
  let lines: string[] = [];
  let isFenced = false;
  const keep = () => { parts.set(heading, lines.join("\n").trim()); };
  for (const line of text.split("\n")) {
    if (FENCE.test(line)) isFenced = !isFenced;
    const named = isFenced ? undefined : HEADING.exec(line)?.[1]?.trimEnd();
    if (named === undefined) {
      lines.push(line);
      continue;
    }
    keep();
    heading = named;
    lines = [];
  }
  keep();
  return parts;
};

/** The parts one change wrote, took out or added, in the order the contract has them now. None when it only put them in another order. */
export const changedParts = (before: string, after: string): readonly ChangedPart[] => {
  const was = partsOf(before);
  const is = partsOf(after);
  return [...new Set([...is.keys(), ...was.keys()])]
    .map((heading) => ({ heading, before: was.get(heading) ?? "", after: is.get(heading) ?? "" }))
    .filter((part) => part.before !== part.after);
};
