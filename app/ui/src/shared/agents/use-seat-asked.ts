import type { AgentInfo, Seat } from "@contracts/agents";
import { EFFORT_SUPPORT } from "@contracts/agents";
import { useCallback, useEffect, useRef } from "react";
import { nearestOffered, type Offered, offeredOf, seatOffered } from "./offered-models";
import { connectionOf, useAgents } from "./use-agents";
import { EFFORT_GAPS, effortsOf, type EffortUse } from "./use-efforts";

/** A seat an agent asked for, as its own agent takes it. */
export interface AskedSeat {
  readonly seat: Seat;
  /** What to tell the one who asked: the model is not among those listed, though it may still run. */
  readonly note: string | null;
}

/**
 * A seat an agent asks for, checked against what the seat's own agent lists. An effort it does not
 * take is refused with those it does; a model it does not list goes through and is said to be
 * unlisted, since it may still run. An agent or connection nobody has is the core's to refuse.
 */
export const askedSeat = (agents: readonly AgentInfo[], seat: Seat, use: EffortUse): AskedSeat => {
  const agent = agents.find((candidate) => candidate.host === seat.host);
  const models = (agent === undefined ? undefined : connectionOf(agent, seat.connection))?.models ?? [];
  if (agent === undefined || models.length === 0) return { seat, note: null };
  const support = use === "chat" ? agent.capabilities.chatEffort : agent.capabilities.shiftEffort;
  const offered: Offered = { [seat.host]: { models, takesEffort: support === EFFORT_SUPPORT.native } };
  const found = seatOffered(offered, seat);
  if (found !== null) return { seat: { ...found, ...(seat.connection === undefined ? {} : { connection: seat.connection }) }, note: null };
  const isListed = models.some((model) => model.id === seat.model) || (offeredOf(offered)[seat.host] ?? []).some((each) => each.model === seat.model);
  const nearest = JSON.stringify(nearestOffered(offered, seat));
  if (seat.effort !== undefined) {
    const { efforts, gap } = effortsOf(agents, seat, use);
    const isTaken = gap === EFFORT_GAPS.unlisted || efforts.includes(seat.effort);
    if (isListed || !isTaken) throw new Error(`${seat.host} does not run ${seat.model ?? "its default model"} at the effort ${seat.effort}; it offers ${nearest}`);
  }
  return { seat, note: seat.model === undefined || isListed ? null : `${seat.host} does not list the model ${seat.model}. It may still run; those listed nearest to it: ${nearest}` };
};

/** `askedSeat` against the agents as they stand when it is called. */
export const useSeatAsked = (use: EffortUse): ((seat: Seat) => AskedSeat) => {
  const { agents } = useAgents();
  const latest = useRef(agents);
  useEffect(() => {
    latest.current = agents;
  });
  return useCallback((seat) => askedSeat(latest.current, seat, use), [use]);
};
