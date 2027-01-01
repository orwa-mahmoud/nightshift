import { TOLD_KINDS, type ToldEntry, type ToldKind } from "@contracts/told";
import { type Box, groupBlocks } from "@shared/ui/treemap";
import { entryKey, type Hold, HOLDS, holdOf, takesRoom } from "./standing";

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
  const held = entries.filter(takesRoom);
  const kinds = Object.values(TOLD_KINDS).map((kind) => ({ group: kind, parts: held.filter((entry) => entry.kind === kind) }));
  return groupBlocks(kinds, ({ tokens }) => tokens, OWN_BLOCK, aspect).map(({ group, parts, weight, box }) => ({
    key: parts.map(entryKey).join("|"),
    kind: group,
    hold: parts.every((entry) => holdOf(entry) === HOLDS.short) ? HOLDS.short : HOLDS.held,
    entries: parts,
    tokens: weight,
    box,
  }));
};
