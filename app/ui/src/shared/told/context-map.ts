import { TOLD_KINDS, type ToldEntry, type ToldKind } from "@contracts/told";
import { type Box, boxesOf, WHOLE } from "@shared/ui/treemap";
import { entryKey, type Hold, HOLDS, holdOf, takesRoom, tokensOf } from "./standing";

/** The least share of the picture an entry needs to have a block of its own. */
const OWN_BLOCK = 0.02;

/** One block of the picture: an entry, or the small ones of its kind together. */
export interface ContextBlock {
  readonly key: string;
  readonly kind: ToldKind;
  readonly hold: Hold;
  readonly entries: readonly ToldEntry[];
  readonly tokens: number;
  readonly box: Box;
}

/** What the agent holds, as blocks in proportion to the room each takes: every kind together, the largest first. */
export const contextBlocks = (entries: readonly ToldEntry[], aspect: number): readonly ContextBlock[] => {
  const held = entries.filter((entry) => takesRoom(entry) && entry.tokens > 0);
  const total = tokensOf(held);
  const kinds = Object.values(TOLD_KINDS)
    .map((kind) => ({ kind, entries: held.filter((entry) => entry.kind === kind) }))
    .filter((group) => group.entries.length > 0)
    .sort((left, right) => tokensOf(right.entries) - tokensOf(left.entries));
  const places = boxesOf(kinds.map((group) => tokensOf(group.entries)), WHOLE, aspect);
  return kinds.flatMap((group, at) => {
    const small = group.entries.filter((entry) => entry.tokens < total * OWN_BLOCK);
    // One small entry alone keeps its name: joining it to nothing would only hide it.
    const joined = small.length > 1 ? small : [];
    const parts = [...group.entries.filter((entry) => !joined.includes(entry)).map((entry) => [entry]), ...(joined.length === 0 ? [] : [joined])].sort((left, right) => tokensOf(right) - tokensOf(left));
    const boxes = boxesOf(parts.map(tokensOf), places[at] ?? WHOLE, aspect);
    return parts.map((part, index) => ({
      key: part.map(entryKey).join("|"),
      kind: group.kind,
      hold: part.every((entry) => holdOf(entry) === HOLDS.short) ? HOLDS.short : HOLDS.held,
      entries: part,
      tokens: tokensOf(part),
      box: boxes[index] ?? WHOLE,
    }));
  });
};
