import type { ControlAgent, ControlProcess } from "@contracts/control-room";
import { AGENT_ROLES, type AgentRole } from "@contracts/shifts";
import { AGENT_DOING, type AgentDoing } from "@contracts/control-room";
import { plainWords } from "@shared/markdown/parse";

/** The name of the folder itself. */
const folderName = (path: string): string => path.split(/[\\/]/).findLast((part) => part !== "") ?? path;

/** What an agent is working on, in the nearest words its records have: its item, its shift, its conversation, else its folder. */
export const workOf = ({ shift, conversations, folder, hostTitle }: ControlAgent): string => {
  const [only, ...more] = conversations;
  const titled = more.length === 0 ? only?.title : null;
  return plainWords(shift?.item?.title ?? shift?.title ?? titled ?? (folder === null ? hostTitle : folderName(folder)));
};

const ROLES: readonly string[] = Object.values(AGENT_ROLES);

/** The role it has on its shift; null for one the screens do not know. */
export const roleOf = ({ shift }: ControlAgent): AgentRole | null => (shift !== null && ROLES.includes(shift.role) ? (shift.role as AgentRole) : null);

/** The models its conversations run on, each once. */
export const modelsOf = ({ conversations }: ControlAgent): readonly string[] => [...new Set(conversations.flatMap(({ model }) => (model === null ? [] : [model])))];

const ORDER: readonly AgentDoing[] = [AGENT_DOING.working, AGENT_DOING.waiting, AGENT_DOING.idle, AGENT_DOING.unknown];

/** Who works comes first, then who waits for the person; within each, in the order they started, so that no card jumps as its figures change. */
export const inOrder = (agents: readonly ControlAgent[]): readonly ControlAgent[] =>
  [...agents].sort((one, other) => ORDER.indexOf(one.doing) - ORDER.indexOf(other.doing) || (one.startedAt ?? 0) - (other.startedAt ?? 0) || one.pid - other.pid);

/** How many of `processes` are below `pid`, however deep. */
export const countBelow = (processes: readonly ControlProcess[], pid: number): number => {
  const below = new Set([pid]);
  // The list is in no order of who started whom, so it is gone over until nothing is added.
  for (let size = 0; size !== below.size; ) {
    size = below.size;
    for (const one of processes) if (one.parent !== null && below.has(one.parent)) below.add(one.pid);
  }
  return below.size - 1;
};
