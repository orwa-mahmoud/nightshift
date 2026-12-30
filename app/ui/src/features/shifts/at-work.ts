import type { ShiftItem, ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import type { Night } from "./night";
import { glanceOf } from "./floor/glance";
import { COORDINATOR, floorAt, type FloorWorker, HELPER, WORKER_STATES, type WorkerRole } from "./floor/replay";

/** Who works on a shift at this moment, each agent once, and whether the shift waits out a usage limit. */
export interface AtWork {
  readonly agents: readonly FloorWorker[];
  /** How many subagents work beside them that no record names. */
  readonly subagents: number;
  readonly waits: boolean;
  /** The items begun and not done that nobody works on: whoever did is gone. */
  readonly dropped: ReadonlySet<string>;
}

export const NOBODY: AtWork = { agents: [], subagents: 0, waits: false, dropped: new Set() };

/** The Coordinator of a running shift whose records tell no moment of its own yet. */
const DIRECTING: FloorWorker = { id: COORDINATOR, role: COORDINATOR, number: null, itemId: null, state: WORKER_STATES.working };

/**
 * The agents at work, as the 3D floor has them at the newest moment: each at the item it holds, the
 * Coordinator at one only while nobody else does. Nobody works on a shift that is not running, and a
 * Coordinator whose session is gone or stopped works on none.
 */
export const atWork = (shift: Pick<ShiftSummary, "state" | "gone" | "idleSince" | "subagents">, items: readonly ShiftItem[], timeline: Pick<Night, "events" | "after"> | undefined): AtWork => {
  if (shift.state !== SHIFT_STATES.armed || timeline === undefined) return NOBODY;
  const floor = floorAt(items, timeline.events, Number.MAX_SAFE_INTEGER, timeline.after);
  const { workers } = glanceOf(floor);
  const told = workers.some((worker) => worker.role === COORDINATOR) ? workers : [DIRECTING, ...workers];
  const agents = told.filter((worker) => worker.state === WORKER_STATES.working && !(worker.role === COORDINATOR && (shift.gone !== undefined || shift.idleSince !== undefined)));
  const held = new Set(agents.map((worker) => worker.itemId));
  const dropped = floor.stations.filter((station) => !held.has(station.itemId) && (station.left !== null || shift.gone !== undefined)).map((station) => station.itemId);
  return { agents, subagents: shift.subagents ?? 0, waits: floor.paused, dropped: new Set(dropped) };
};

/** Whether an agent's conversation works the shift now, which holds a context to look at. A stop lets go of it at once. */
export const hasContext = (shift: Pick<ShiftSummary, "state" | "gone">): boolean => shift.state === SHIFT_STATES.armed && shift.gone === undefined;

/** How many work in all. */
export const headcount = ({ agents, subagents }: Pick<AtWork, "agents" | "subagents">): number => agents.length + subagents;

/** Every role somebody at work can have, in the order they are counted. */
const WORKER_ROLES: readonly WorkerRole[] = [...Object.values(AGENT_ROLES), HELPER];

/** How many of `agents` work in each role, the Coordinator first; a role nobody has is left out. */
export const byRole = (agents: readonly Pick<FloorWorker, "role">[]): readonly { readonly role: WorkerRole; readonly count: number }[] =>
  WORKER_ROLES.flatMap((role) => {
    const count = agents.filter((agent) => agent.role === role).length;
    return count === 0 ? [] : [{ role, count }];
  });
