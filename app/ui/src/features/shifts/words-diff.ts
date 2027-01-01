/** Whether a run of text stands on both sides of a change, or only on one. */
export const RUNS = { same: "same", removed: "removed", added: "added" } as const;
export interface Run {
  readonly kind: (typeof RUNS)[keyof typeof RUNS];
  readonly text: string;
}

/** The most pairs of words compared one by one; a longer stretch is told as written anew. */
const MOST_PAIRS = 4_000_000;

const words = new Intl.Segmenter(undefined, { granularity: "word" });
/** The words of a text with the spaces and marks between them, in any script. */
const wordsOf = (text: string): readonly string[] => Array.from(words.segment(text), ({ segment }) => segment);

const isSpace = (text: string): boolean => text.trim() === "";

/** How many words from `i` of `before` and from `j` of `after` on are common to both, for every pair, row by row. */
const commonFrom = (before: readonly string[], after: readonly string[]): Uint32Array => {
  const width = after.length + 1;
  const common = new Uint32Array((before.length + 1) * width);
  const at = (i: number, j: number) => common[i * width + j] ?? 0;
  for (let i = before.length - 1; i >= 0; i -= 1) {
    for (let j = after.length - 1; j >= 0; j -= 1) common[i * width + j] = before[i] === after[j] ? at(i + 1, j + 1) + 1 : Math.max(at(i + 1, j), at(i, j + 1));
  }
  return common;
};

/** The words in order, each as kept, removed or added. */
const compared = (before: readonly string[], after: readonly string[]): readonly Run[] => {
  const removed = (text: string): Run => ({ kind: RUNS.removed, text });
  const added = (text: string): Run => ({ kind: RUNS.added, text });
  if (before.length * after.length > MOST_PAIRS) return [...before.map(removed), ...after.map(added)];
  const common = commonFrom(before, after);
  const width = after.length + 1;
  const out: Run[] = [];
  let i = 0;
  let j = 0;
  while (i < before.length && j < after.length) {
    const [was = "", is = ""] = [before[i], after[j]];
    if (was === is) {
      out.push({ kind: RUNS.same, text: was });
      i += 1;
      j += 1;
    } else if ((common[(i + 1) * width + j] ?? 0) >= (common[i * width + j + 1] ?? 0)) {
      out.push(removed(was));
      i += 1;
    } else {
      out.push(added(is));
      j += 1;
    }
  }
  return [...out, ...before.slice(i).map(removed), ...after.slice(j).map(added)];
};

/** Neighbouring words as one run. Within one stretch of changes, the removed words come first, and a space between two of them belongs to both. */
const gathered = (each: readonly Run[]): readonly Run[] => {
  const out: Run[] = [];
  let same = "";
  let removed = "";
  let added = "";
  const keep = (kind: Run["kind"], text: string) => { if (text !== "") out.push({ kind, text }); };
  const close = () => {
    keep(RUNS.removed, removed);
    keep(RUNS.added, added);
    removed = "";
    added = "";
  };
  for (const { kind, text } of each) {
    if (kind === RUNS.same) {
      same += text;
      continue;
    }
    if (same !== "") {
      if (isSpace(same) && removed !== "" && added !== "") {
        removed += same;
        added += same;
      } else {
        close();
        keep(RUNS.same, same);
      }
      same = "";
    }
    if (kind === RUNS.removed) removed += text;
    else added += text;
  }
  close();
  keep(RUNS.same, same);
  return out;
};

/** The old and the new text as one: what both say, and the words only one of them has. */
export const wordsDiff = (before: string, after: string): readonly Run[] => {
  const [was, is] = [wordsOf(before), wordsOf(after)];
  const shorter = Math.min(was.length, is.length);
  let start = 0;
  while (start < shorter && was[start] === is[start]) start += 1;
  let end = 0;
  while (end < shorter - start && was[was.length - 1 - end] === is[is.length - 1 - end]) end += 1;
  const same = (texts: readonly string[]): Run => ({ kind: RUNS.same, text: texts.join("") });
  return gathered([same(was.slice(0, start)), ...compared(was.slice(start, was.length - end), is.slice(start, is.length - end)), same(was.slice(was.length - end))]);
};
