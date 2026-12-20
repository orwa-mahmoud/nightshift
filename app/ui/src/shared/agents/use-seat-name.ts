import { type Seat, seatText } from "@contracts/agents";
import { familiesOf, spokenId } from "./model-families";
import { useAgents, useAgentTitle, useModelChoices } from "./use-agents";

/** A seat as the pickers name it, also when it names a model without the effort its ids carry; its own words when no agent lists it. */
export const useSeatName = (projectId?: string): ((seat: Seat) => string) => {
  const choices = useModelChoices(projectId === undefined ? {} : { projectId });
  const titleOf = useAgentTitle();
  const { agents } = useAgents();
  const familyLabel = ({ host, model }: Seat): string | undefined =>
    familiesOf(agents.find((agent) => agent.host === host)?.connections.flatMap((connection) => connection.models) ?? []).find((family) => family.id === model)?.label;
  return ({ effort, ...seat }) => {
    const named = choices.find((choice) => choice.value === seatText(seat))?.label ?? [titleOf(seat.host), familyLabel(seat) ?? (seat.model === undefined ? undefined : spokenId(seat.model))].filter((part) => part !== undefined).join(" · ");
    return effort === undefined ? named : `${named} · ${effort}`;
  };
};
