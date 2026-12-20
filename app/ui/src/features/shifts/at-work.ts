import type { AgentRole, ShiftItem, ShiftSummary } from "@contracts/shifts";
import { AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { glanceOf } from "./floor/glance";
import { COORDINATOR, floorAt, type FloorWorker, WORKER_STATES } from "./floor/replay";

/** Who works on a shift at this moment, each agent once, and whether the shift waits out a usage limit. */
export interface AtWork {
  readonly agents: readonly FloorWorker[];
  readonly waits: boolean;
}

const NOBODY: AtWork = { agents: [], waits: false };

/** The Coordinator of a running shift whose records tell no moment of its own yet. */
const DIRECTING: FloorWorker = { id: COORDINATOR, role: COORDINATOR, number: null, itemId: null, state: WORKER_STATES.working };

/**
 * The agents at work, as the 3D floor has them at the newest moment: each at the item it holds, the
 * Coordinator at one only while nobody else does. Nobody works on a shift that is not running.
 */
export const atWork = (shift: Pick<ShiftSummary, "state">, items: readonly ShiftItem[], timeline: TimelineResponse | undefined): AtWork => {
  if (shift.state !== SHIFT_STATES.armed || timeline === undefined) return NOBODY;
  const floor = floorAt(items, timeline.events, Number.MAX_SAFE_INTEGER, timeline.after);
  const { workers } = glanceOf(floor);
  const told = workers.some((worker) => worker.role === COORDINATOR) ? workers : [DIRECTING, ...workers];
  return { agents: told.filter((worker) => worker.state === WORKER_STATES.working), waits: floor.paused };
};

/** How many of `agents` work in each role, the Coordinator first; a role nobody has is left out. */
export const byRole = (agents: readonly Pick<FloorWorker, "role">[]): readonly { readonly role: AgentRole; readonly count: number }[] =>
  Object.values(AGENT_ROLES).flatMap((role) => {
    const count = agents.filter((agent) => agent.role === role).length;
    return count === 0 ? [] : [{ role, count }];
  });
