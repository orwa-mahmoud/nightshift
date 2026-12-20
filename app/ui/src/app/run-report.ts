import type { ShiftDetail, ShiftSummary } from "@contracts/shifts";
import { ITEM_STATES, SHIFT_STATES } from "@contracts/shifts";
import type { TimelineEvent } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";

/** Where a run stands, in words an agent can repeat to a person. */
const STANDS = { [SHIFT_STATES.armed]: "running", [SHIFT_STATES.stopped]: "stopped", [SHIFT_STATES.ended]: "ended", [SHIFT_STATES.notArmed]: "not started" } as const;

/** What an agent does now, or why it no longer works. */
const helperNow = (run: ShiftDetail, helper: ShiftSummary, events: readonly TimelineEvent[]): string => {
  if (helper.state === SHIFT_STATES.armed) return "at work";
  const ended = events.findLast((event) => event.kind === TIMELINE_KINDS.agentEnded && event.itemId === helper.itemId && event.role === helper.role && event.number === helper.number);
  if (ended !== undefined && ended.left !== null) return `left before it was done: ${[ended.left, ended.said].filter((part) => part !== null).join(", ")}`;
  const item = run.items.find((each) => each.id === helper.itemId);
  return item?.state === ITEM_STATES.open ? "finished its work; the Coordinator checks it and brings it in" : "finished, and its work is in";
};

/** How far a run is: its items, what it is on, and what each agent does. */
export const progressOf = (run: ShiftDetail, events: readonly TimelineEvent[]) => ({
  shiftId: run.id,
  title: run.title,
  now: STANDS[run.state],
  open: run.open,
  ticked: run.ticked,
  stopped: run.stopped,
  openItemId: run.openItemId,
  agents: run.agents.map((helper) => ({ shiftId: helper.id, role: helper.role, number: helper.number, itemId: helper.itemId, now: helperNow(run, helper, events), models: helper.models })),
});

/** What a run actually came to: how far it is, with each item and who it is meant for, and each check's result, as the records say. */
export const reportOf = (run: ShiftDetail, events: readonly TimelineEvent[]) => ({
  ...progressOf(run, events),
  items: run.items.map((item) => ({ number: item.number, id: item.id, title: item.title, state: item.state, meantFor: item.builder })),
  checks: run.checks.map((check) => ({ command: check.command, itemId: check.itemId, result: check.result })),
});
