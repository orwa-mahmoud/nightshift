import type { RunDetail, RunSummary } from "@contracts/runs";
import { ITEM_STATES, RUN_STATES } from "@contracts/runs";
import type { TimelineEvent } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";

/** Where a run stands, in words an agent can repeat to a person. */
const STANDS = { [RUN_STATES.armed]: "running", [RUN_STATES.stopped]: "stopped", [RUN_STATES.ended]: "ended", [RUN_STATES.notArmed]: "not started" } as const;

/** What a helper does now, or why it no longer works. */
const helperNow = (run: RunDetail, helper: RunSummary, events: readonly TimelineEvent[]): string => {
  if (helper.state === RUN_STATES.armed) return "at work";
  const ended = events.filter((event) => event.kind === TIMELINE_KINDS.helperEnded && event.itemId === helper.itemId && event.role === helper.role).at(-1);
  if (ended !== undefined && ended.left !== null) return `left before it was done: ${[ended.left, ended.said].filter((part) => part !== null).join(", ")}`;
  const item = run.items.find((each) => each.id === helper.itemId);
  return item?.state === ITEM_STATES.open ? "finished its work; the main agent checks it and brings it in" : "finished, and its work is in";
};

/** How far a run is: its items, what it is on, and what each helper does. */
export const progressOf = (run: RunDetail, events: readonly TimelineEvent[]) => ({
  runId: run.id,
  title: run.title,
  now: STANDS[run.state],
  open: run.open,
  ticked: run.ticked,
  stopped: run.stopped,
  openItemId: run.openItemId,
  helpers: run.helpers.map((helper) => ({ runId: helper.id, role: helper.role, itemId: helper.itemId, now: helperNow(run, helper, events), models: helper.models })),
});

/** What a run actually came to: how far it is, with each item and who it is meant for, and each check's result, as the records say. */
export const reportOf = (run: RunDetail, events: readonly TimelineEvent[]) => ({
  ...progressOf(run, events),
  items: run.items.map((item) => ({ number: item.number, id: item.id, title: item.title, state: item.state, meantFor: item.worker })),
  checks: run.checks.map((check) => ({ command: check.command, itemId: check.itemId, result: check.result })),
});
