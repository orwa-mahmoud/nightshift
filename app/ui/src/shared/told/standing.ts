import { TOLD_STANDINGS, type ToldEntry, type ToldStanding } from "@contracts/told";

/** How an agent has a part of what it was told: held as it is, held shortened, or read only when its work needs it. */
export const HOLDS = { held: "held", short: "short", later: "later" } as const;
export type Hold = (typeof HOLDS)[keyof typeof HOLDS];

const HOLD_OF: Readonly<Record<ToldStanding, Hold>> = {
  [TOLD_STANDINGS.whole]: HOLDS.held,
  [TOLD_STANDINGS.expected]: HOLDS.held,
  [TOLD_STANDINGS.start]: HOLDS.short,
  [TOLD_STANDINGS.named]: HOLDS.short,
  [TOLD_STANDINGS.later]: HOLDS.later,
  [TOLD_STANDINGS.unread]: HOLDS.later,
};
export const holdOf = ({ standing }: ToldEntry): Hold => HOLD_OF[standing];

/** Whether an entry takes room in the conversation now. */
export const takesRoom = (entry: ToldEntry): boolean => holdOf(entry) !== HOLDS.later;

export const tokensOf = (entries: readonly ToldEntry[]): number => entries.reduce((sum, { tokens }) => sum + tokens, 0);

export const entryKey = ({ kind, part, path, name }: ToldEntry): string => [kind, part, path, name].join(" ");
