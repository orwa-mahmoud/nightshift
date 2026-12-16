import { type Seat, seatText } from "@contracts/agents";
import { useAgentTitle, useModelChoices } from "./use-agents";

/** A seat as the pickers name it; its own words when no picker lists it. */
export const useSeatName = (projectId?: string): ((seat: Seat) => string) => {
  const choices = useModelChoices(projectId === undefined ? {} : { projectId });
  const titleOf = useAgentTitle();
  return ({ effort, ...seat }) => {
    const named = choices.find((choice) => choice.value === seatText(seat))?.label ?? [titleOf(seat.host), seat.model].filter((part) => part !== undefined).join(" · ");
    return effort === undefined ? named : `${named} · ${effort}`;
  };
};
