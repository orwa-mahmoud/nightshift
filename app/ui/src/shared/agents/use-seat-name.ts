import { type Seat, seatText } from "@contracts/agents";
import { familiesOf, spokenId } from "./model-families";
import { useAgents, useAgentTitle, useConnectionName, useModelChoices } from "./use-agents";

/** A seat as the pickers name it, with its connection when that is not the agent's default, also when it names a model without the effort its ids carry; its own words when no agent lists it. */
export const useSeatName = (projectId?: string): ((seat: Seat) => string) => {
  const choices = useModelChoices({ connections: true, ...(projectId === undefined ? {} : { projectId }) });
  const titleOf = useAgentTitle();
  const connectionName = useConnectionName();
  const { agents } = useAgents();
  /** The seat without a connection that is its agent's default, which the pickers leave out too. */
  const plainly = ({ connection, ...seat }: Seat): Seat =>
    connection === undefined || connection === agents.find((agent) => agent.host === seat.host)?.defaultConnection ? seat : { ...seat, connection };
  const connectionLabel = ({ host, connection }: Seat): string | undefined => {
    const known = agents.find((agent) => agent.host === host)?.connections.find((candidate) => candidate.id === connection);
    return known === undefined ? connection : connectionName(known);
  };
  const familyLabel = ({ host, model }: Seat): string | undefined =>
    familiesOf(agents.find((agent) => agent.host === host)?.connections.flatMap((connection) => connection.models) ?? []).find((family) => family.id === model)?.label;
  return ({ effort, ...rest }) => {
    const seat = plainly(rest);
    const named = choices.find((choice) => choice.value === seatText(seat))?.label ?? [titleOf(seat.host), connectionLabel(seat), familyLabel(seat) ?? (seat.model === undefined ? undefined : spokenId(seat.model))].filter((part) => part !== undefined).join(" · ");
    return effort === undefined ? named : `${named} · ${effort}`;
  };
};
