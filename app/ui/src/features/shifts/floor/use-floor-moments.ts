import type { NightEvent } from "../night";
import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import type { TimelineKind } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { useAppEvents, useAppStreamOpened } from "@shared/api/use-app-events";
import { useCallback, useMemo, useState } from "react";
import { useTimeline } from "../api";
import { withLive } from "./replay";

/** Moments that give work to somebody. */
const TAKES_WORK: ReadonlySet<TimelineKind> = new Set([TIMELINE_KINDS.itemStarted, TIMELINE_KINDS.agentJoined]);

/** A shift's timeline and every moment of it, those still arriving from a running shift included. */
export const useFloorMoments = (projectId: string, shiftId: string) => {
  const timeline = useTimeline(projectId, shiftId);
  const [extra, setExtra] = useState<readonly NightEvent[]>([]);
  const events = useMemo(() => withLive(timeline.data?.events ?? [], extra), [timeline.data, extra]);

  // New moments of a running shift arrive on the live stream.
  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type !== EVENT_TYPES.timeline || event.projectId !== projectId || event.shiftId !== shiftId) return;
      const add = () => { setExtra((current) => [...current, event.event]); };
      // Who took the work is in the timeline, not in the moment, so the moment waits for it.
      if (TAKES_WORK.has(event.event.kind)) void timeline.refetch().finally(add);
      else add();
    },
    [projectId, shiftId, timeline.refetch],
  );
  useAppEvents(onEvent);
  // Moments sent while the live stream was broken are read again from the timeline, in order, once.
  const refetchTimeline = useCallback(() => void timeline.refetch(), [timeline.refetch]);
  useAppStreamOpened(refetchTimeline);
  return { timeline, events };
};
