import type { ShiftDetail, ShiftItem, SnagEntry } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import type { ProjectDecision } from "@shared/decisions/answer";

/** The parts of an open item, the same ones for every item. */
export const ITEM_TABS = { plan: "plan", receipt: "receipt", evidence: "evidence", review: "review", decisions: "decisions", findings: "findings", ran: "ran", usage: "usage" } as const;
export type ItemTab = (typeof ITEM_TABS)[keyof typeof ITEM_TABS];

/** The section of an item's plan that lists its changes. */
export const CHANGES_SECTION = "changes";

/** Opens an item of the shift at one of its parts, and its plan at a section when one is named. */
export type OpensItem = (itemId: string, tab: ItemTab, section?: string) => void;

/** How the words of a finding name items: "item 3", "items 3, 4 and 7". */
const NAMED_ITEMS = /\bitems?\s((?:[#\d\s,&]|and\b)+)/gi;
/** What stands between the numbers of one such list. */
const BETWEEN_NUMBERS = /[,&]|\band\b/i;

/** The numbers in the words after "items"; a number that follows another with nothing between them is no part of the list. */
const numbersIn = (named: string): readonly number[] => named.split(BETWEEN_NUMBERS).flatMap((part) => (/\d+/.exec(part) ?? []).map(Number));

/** The items of the shift a finding belongs to: the one its record names or, for an older one without it, those its words name by number. */
export const itemsNamed = ({ itemId, text }: Pick<SnagEntry, "itemId" | "text">, items: readonly ShiftItem[]): readonly ShiftItem[] => {
  if (itemId !== null) return items.filter((item) => item.id === itemId);
  const numbers = new Set([...text.matchAll(NAMED_ITEMS)].flatMap(([, named = ""]) => numbersIn(named)));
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
