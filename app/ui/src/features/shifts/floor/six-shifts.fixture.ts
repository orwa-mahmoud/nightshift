import type { ShiftItem } from "@contracts/shifts";
import type { TimelineEvent, TimelineKind, TimelineResponse } from "@contracts/timeline";

/**
 * A shift with six runs at once: the coordinator on item 1 and five agents on items 2 to 6. Item 7
 * comes after items 1 and 2. Item 2 goes to a reviewer and comes back, item 4's agent fails and is
 * started again, and item 5 parks a decision nobody has answered.
 */
export const SIX_ITEMS: ShiftItem[] = [
  { number: 1, id: "a1aa", title: "Draw the export.", state: "ticked", closing: null, ownerMarked: false, receiptId: "01-draw-a1aa", criteria: [], builder: null },
  { number: 2, id: "b2bb", title: "Keep the headings.", state: "ticked", closing: null, ownerMarked: false, receiptId: "02-keep-b2bb", criteria: [], builder: null },
  { number: 3, id: "c3cc", title: "Name the files.", state: "ticked", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
  { number: 4, id: "d4dd", title: "Write the index.", state: "open", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
  { number: 5, id: "e5ee", title: "Pick a folder.", state: "open", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
  { number: 6, id: "f6ff", title: "Count the notes.", state: "open", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
  { number: 7, id: "g7gg", title: "Ship the export.", state: "open", closing: null, ownerMarked: false, receiptId: null, criteria: [], builder: null },
];

export const SIX_ORDER: TimelineResponse["after"] = { g7gg: ["a1aa", "b2bb"] };

export const DECISION_ID = "k7qm";

export const sixAt = (time: string): string => `2026-11-18T${time}:00+04:00`;

const moment = (time: string, kind: TimelineKind, itemId: string | null = null, extra: Partial<TimelineEvent> = {}): TimelineEvent => ({
  id: `${kind}:${itemId ?? ""}:${extra.role ?? ""}:${time}`,
  kind,
  at: sixAt(time),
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

const helper = { role: "builder" } as const;
const review = { role: "reviewer" } as const;

export const SIX_EVENTS: TimelineEvent[] = [
  moment("06:00", "start"),
  moment("06:00", "item-started", "a1aa"),
  moment("06:01", "agent-joined", "b2bb", helper),
  moment("06:01", "agent-joined", "c3cc", helper),
  moment("06:02", "agent-joined", "d4dd", helper),
  moment("06:02", "agent-joined", "e5ee", helper),
  moment("06:03", "agent-joined", "f6ff", helper),
  moment("06:10", "decision-parked", "e5ee", { decisionId: DECISION_ID, title: "Which folder?" }),
  moment("06:20", "agent-ended", "d4dd", { ...helper, failed: true }),
  moment("06:25", "agent-joined", "d4dd", helper),
  moment("06:30", "agent-ended", "b2bb", helper),
  moment("06:31", "agent-joined", "b2bb", review),
  moment("06:40", "agent-ended", "b2bb", review),
  moment("06:45", "item-finished", "b2bb"),
  moment("06:50", "item-finished", "a1aa"),
  moment("06:55", "item-started", "g7gg"),
  moment("07:00", "agent-ended", "c3cc", helper),
  moment("07:00", "item-finished", "c3cc"),
];

export const SIX_TIMELINE: TimelineResponse = {
  projectId: "p1",
  shiftId: "2026-11-18~export-notes",
  events: SIX_EVENTS,
  decisions: { parked: 1, answered: 0 },
  after: SIX_ORDER,
  seats: [],
  records: [],
};
