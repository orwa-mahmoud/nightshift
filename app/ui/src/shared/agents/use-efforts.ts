import { EFFORT_SUPPORT, seatOf } from "@contracts/agents";
import { useAgents } from "./use-agents";

/** The efforts a picked seat's model takes: its own, else every effort its connection's models take; and whether its agent applies one at all, in a conversation or in a shift. */
export const useEfforts = (choice: string | null, use: "chat" | "shift" = "chat"): { efforts: string[]; applies: boolean } => {
  const { agents } = useAgents();
  const seat = choice === null ? null : seatOf(choice);
  const agent = seat === null ? undefined : agents.find((candidate) => candidate.host === seat.host);
  if (seat === null || agent === undefined) return { efforts: [], applies: true };
  const connection = agent.connections.find((candidate) => candidate.id === (seat.connection ?? agent.defaultConnection));
  const models = connection?.models ?? [];
  const own = models.find((model) => model.id === seat.model)?.efforts ?? [];
  return { efforts: [...new Set(own.length > 0 ? own : models.flatMap((model) => model.efforts))], applies: (use === "chat" ? agent.capabilities.chatEffort : agent.capabilities.shiftEffort) !== EFFORT_SUPPORT.none };
};
