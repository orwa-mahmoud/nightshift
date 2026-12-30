import type { ShiftDetail, ShiftSummary } from "@contracts/shifts";
import { ITEM_STATES, SHIFT_STATES } from "@contracts/shifts";
import type { NightEvent } from "@features/shifts/night";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { type AtWork, atWork } from "@features/shifts/at-work";
import { isoOfEpoch } from "@core/time";
import { isDoneUnrecorded, standingOf } from "@shared/shifts/standing";

/** Where a shift stands, in words an agent can repeat to a person. */
const STANDS = { [SHIFT_STATES.armed]: "running", [SHIFT_STATES.stopped]: "stopped", [SHIFT_STATES.ended]: "ended", [SHIFT_STATES.notArmed]: "not started" } as const;

/** Where a shift stands, also when nobody works it any more. */
const standsNow = (shift: ShiftDetail): string => {
  if (shift.gone !== undefined) return "nobody works on it: its Coordinator is gone";
  if (shift.evidenceMissing !== undefined) return `every item is done, and evidence is missing for: ${shift.evidenceMissing.join(", ")}`;
  if (isDoneUnrecorded(shift)) return "every item is done, and no run of it is on record";
  return standingOf(shift) === SHIFT_STATES.ended ? STANDS[SHIFT_STATES.ended] : STANDS[shift.state];
};

/** What an agent does now, or why it no longer works. */
const helperNow = (shift: ShiftDetail, helper: ShiftSummary, events: readonly NightEvent[]): string => {
  if (helper.state === SHIFT_STATES.armed && helper.gone === undefined) return "at work";
  const ended = events.findLast((event) => event.kind === TIMELINE_KINDS.agentEnded && event.itemId === helper.itemId && event.role === helper.role && event.number === helper.number);
  if (ended !== undefined && ended.left !== null) return `left before it was done: ${[ended.left, ended.said].filter((part) => part !== null).join(", ")}`;
  if (helper.gone !== undefined) return `left before it was done: ${helper.gone}`;
  const item = shift.items.find((each) => each.id === helper.itemId);
  return item?.state === ITEM_STATES.open ? "finished its work; the Coordinator checks it and brings it in" : "finished, and its work is in";
};

/** The ids of the items somebody works on now, in list order. */
const inHand = (shift: ShiftDetail, agents: AtWork["agents"]): readonly string[] => {
  const held = new Set(agents.map((agent) => agent.itemId));
  return shift.items.filter((item) => held.has(item.id)).map((item) => item.id);
};

/** How far a shift is: its items, which of them are in hand and which comes next, and what each agent does. */
export const progressOf = (shift: ShiftDetail, events: readonly NightEvent[]) => {
  const { agents } = atWork(shift, shift.items, { events, after: {} });
  return {
  shiftId: shift.id,
  title: shift.title,
  now: standsNow(shift),
  open: shift.open,
  ticked: shift.ticked,
  stopped: shift.stopped,
  itemsInHand: inHand(shift, agents),
  firstOpenItemId: shift.openItemId,
  otherSubagentsAtWork: shift.subagents ?? 0,
  helpersAtWork: agents.flatMap(({ helper }) => (helper === undefined ? [] : [{ host: helper.host, model: helper.model, name: helper.name, itemId: helper.itemId, task: helper.task, since: isoOfEpoch(helper.from) }])),
  agents: shift.agents.map((helper) => ({ shiftId: helper.id, role: helper.role, number: helper.number, itemId: helper.itemId, now: helperNow(shift, helper, events), models: helper.models })),
  };
};

/** What a shift actually came to: how far it is, with each item and who it is meant for, and each check's result, as the records say. */
export const reportOf = (shift: ShiftDetail, events: readonly NightEvent[]) => ({
  ...progressOf(shift, events),
  items: shift.items.map((item) => ({ number: item.number, id: item.id, title: item.title, state: item.state, meantFor: item.builder })),
  checks: shift.checks.map((check) => ({ command: check.command, itemId: check.itemId, result: check.result })),
});
