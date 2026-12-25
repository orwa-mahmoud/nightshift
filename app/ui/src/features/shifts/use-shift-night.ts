import { SHIFT_STATES, type ShiftDetail } from "@contracts/shifts";
import type { TimelineResponse } from "@contracts/timeline";
import { MINUTE_MS } from "@core/time";
import { useMemo } from "react";
import { useNow } from "@shared/hooks/use-now";
import { countedTo, momentsOfAgent, paceOf, paceOfAgent } from "./shift-insights";
import { atWork } from "./at-work";
import { castOf } from "./floor/cast";
import { useCastSeats } from "./floor/characters";

const NO_SEATS: TimelineResponse["seats"] = [];

/** One shift's night as its page tells it: the moments that belong to it, the time they took, who worked it and what is in hand. */
export const useShiftNight = (data: ShiftDetail | undefined, timeline: TimelineResponse | undefined) => {
  const events = useMemo(() => timeline?.events ?? [], [timeline]);
  const decisionCounts = timeline?.decisions;
  // The page of one agent tells that agent's moments and time; the timeline it reads is its whole shift's.
  const own = useMemo(() => (data?.parentId === null || data === undefined ? events : momentsOfAgent(events, data)), [events, data]);
  const now = useNow(data?.state === SHIFT_STATES.armed, MINUTE_MS);
  const pace = useMemo(
    () => {
      if (data !== undefined && data.parentId !== null) return paceOfAgent(own, data, now);
      const until = data === undefined ? null : countedTo(data, now);
      return paceOf(events, decisionCounts ?? { parked: 0, answered: 0 }, until);
    },
    [events, own, decisionCounts, data, now],
  );
  const seats = useCastSeats(timeline?.seats ?? NO_SEATS);
  const ownModel = data?.models[0];
  // Beside its role and item an agent needs no number to tell it from another of its model.
  const cast = useMemo(() => {
    const told = castOf(events, seats, ownModel);
    return { ...told, figures: told.figures.map((figure) => ({ ...figure, twin: null })) };
  }, [events, seats, ownModel?.host, ownModel?.model]);
  const work = useMemo(() => atWork(data ?? { state: SHIFT_STATES.notArmed }, data?.items ?? [], timeline), [data, timeline]);
  return { own, now, pace, cast, work };
};
