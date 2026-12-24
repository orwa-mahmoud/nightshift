import type { ShiftItem } from "@contracts/shifts";
import type { TimelineEvent, TimelineKind, TimelineResponse, TimelineSeat } from "@contracts/timeline";

/**
 * A shift whose agents move into the coordinator's own session. The coordinator restarts four
 * agents on items 1 to 4; each one's CLI exits four seconds later on a spent weekly limit. Four
 * subagents of the coordinator take the items over, and the one on item 1 finishes it.
 */
export const SUBAGENT_ITEMS: ShiftItem[] = [
  { number: 1, id: "a1aa", title: "Read the notes.", state: "ticked", closing: null, receiptId: null, criteria: [], builder: null },
  { number: 2, id: "b2bb", title: "Sort the notes.", state: "open", closing: null, receiptId: null, criteria: [], builder: null },
  { number: 3, id: "c3cc", title: "Name the folders.", state: "open", closing: null, receiptId: null, criteria: [], builder: null },
  { number: 4, id: "d4dd", title: "Write the index.", state: "open", closing: null, receiptId: null, criteria: [], builder: null },
];

export const SPENT = "You've hit your weekly limit · resets 9am (Asia/Dubai)";
export const MODEL = "claude-opus-5-5";

const at = (time: string): string => `2026-12-18T${time}+04:00`;
const seconds = (time: string): number => Date.parse(at(time)) / 1000;

const moment = (time: string, kind: TimelineKind, itemId: string | null = null, extra: Partial<TimelineEvent> = {}): TimelineEvent => ({
  id: `${kind}:${itemId ?? ""}:${time}`,
  kind,
  at: at(time),
  itemId,
  decisionId: null,
  title: null,
  role: null,
  number: null,
  failed: false,
  left: null,
  said: null,
  ...extra,
});

const seat = (from: string, to: string | null, itemId: string, subagent: boolean): TimelineSeat => ({
  from: seconds(from),
  to: to === null ? null : seconds(to),
  itemId,
  role: "builder",
  number: null,
  host: "claude",
  model: MODEL,
  subagent,
  character: null,
});

const ITEMS = SUBAGENT_ITEMS.map((item) => item.id);
const helper = { role: "builder" } as const;

/** When the subagent on item 1 has finished it, and item 1 is done. */
export const FINISHED_AT = at("09:20:30");

export const SUBAGENT_TIMELINE: TimelineResponse = {
  projectId: "p1",
  shiftId: "2026-12-18~notes",
  events: [
    moment("08:50:00", "start"),
    moment("08:55:00", "item-started", "d4dd"),
    ...ITEMS.map((itemId) => moment("09:00:00", "agent-joined", itemId, helper)),
    ...ITEMS.map((itemId) => moment("09:00:04", "agent-ended", itemId, { ...helper, failed: true, left: "out-of-usage", said: SPENT })),
    // Each agent start marks its item as the one in hand, as the records do.
    moment("09:00:30", "item-started", "a1aa"),
    ...ITEMS.map((itemId) => moment("09:00:30", "agent-joined", itemId, helper)),
    moment("09:20:00", "agent-ended", "a1aa", helper),
    moment("09:20:30", "item-finished", "a1aa"),
  ],
  decisions: { parked: 0, answered: 0 },
  after: {},
  seats: [
    ...ITEMS.map((itemId) => seat("09:00:00", "09:00:04", itemId, false)),
    ...ITEMS.map((itemId) => seat("09:00:30", itemId === "a1aa" ? "09:20:00" : null, itemId, true)),
  ],
  records: [],
};
