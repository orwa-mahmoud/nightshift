import { EFFORT_SUPPORT, seatOf } from "@contracts/agents";
import { useAgents } from "./use-agents";

/** The efforts a worker can be started with on a seat's model: none for an agent whose model ids carry theirs, and null when the agent does not say. */
export const useWorkerEfforts = (): ((choice: string) => readonly string[] | null) => {
  const { agents } = useAgents();
  return (choice) => {
    const seat = seatOf(choice);
    const agent = agents.find((candidate) => candidate.host === seat?.host);
    if (seat === null || agent === undefined) return null;
    if (agent.capabilities.workerEffort !== EFFORT_SUPPORT.native) return [];
    const models = agent.connections.find((candidate) => candidate.id === (seat.connection ?? agent.defaultConnection))?.models ?? [];
    const efforts = models.find((model) => model.id === seat.model)?.efforts ?? [];
    return efforts.length === 0 ? null : efforts;
  };
};

/** The efforts a picked seat's model takes: its own, else every effort its connection's models take; and whether its agent applies one at all. */
export const useEfforts = (choice: string | null): { efforts: string[]; applies: boolean } => {
  const { agents } = useAgents();
  const seat = choice === null ? null : seatOf(choice);
  const agent = seat === null ? undefined : agents.find((candidate) => candidate.host === seat.host);
  if (seat === null || agent === undefined) return { efforts: [], applies: true };
  const connection = agent.connections.find((candidate) => candidate.id === (seat.connection ?? agent.defaultConnection));
  const models = connection?.models ?? [];
  const own = models.find((model) => model.id === seat.model)?.efforts ?? [];
  return { efforts: [...new Set(own.length > 0 ? own : models.flatMap((model) => model.efforts))], applies: agent.capabilities.chatEffort !== EFFORT_SUPPORT.none };
};
