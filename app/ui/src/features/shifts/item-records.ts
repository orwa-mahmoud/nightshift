import type { ShiftDetail, ShiftItem, SnagEntry } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import type { ProjectDecision } from "@shared/decisions/answer";

/** The parts of an open item, the same ones for every item. */
export const ITEM_TABS = { plan: "plan", receipt: "receipt", evidence: "evidence", review: "review", decisions: "decisions", findings: "findings", ran: "ran", usage: "usage" } as const;
export type ItemTab = (typeof ITEM_TABS)[keyof typeof ITEM_TABS];

/** Opens an item of the shift at one of its parts. */
export type OpensItem = (itemId: string, tab: ItemTab) => void;

/** How a finding names items: "item 3", "items 3, 4 and 7". A log has no field for it. */
const NAMED_ITEMS = /\bitems?\s+(#?\d+(?:(?:\s*,\s*(?:and\s+)?|\s+and\s+|\s*&\s*)#?\d+)*)/gi;

/** The items of the shift a finding names by number. */
export const itemsNamed = ({ text }: Pick<SnagEntry, "text">, items: readonly ShiftItem[]): readonly ShiftItem[] => {
  const numbers = new Set([...text.matchAll(NAMED_ITEMS)].flatMap(([, named = ""]) => (named.match(/\d+/g) ?? []).map(Number)));
  return items.filter((item) => numbers.has(item.number));
};

/** The item each decision of the shift came up in, by the decision's id: as its own record says, else as the shift's moments and summary do. */
export const itemOfDecisions = (shift: Pick<ShiftDetail, "items" | "review">, events: readonly TimelineEvent[], decisions: readonly ProjectDecision[]): ReadonlyMap<string, string> => {
  const known = new Set(shift.items.map((item) => item.id));
  const said = [...decisions.map(({ id, item }) => ({ decisionId: id, itemId: item })), ...events, ...shift.review.findings];
  const found = new Map<string, string>();
  for (const { decisionId, itemId } of said) if (decisionId !== null && itemId !== null && known.has(itemId) && !found.has(decisionId)) found.set(decisionId, itemId);
  return found;
};
