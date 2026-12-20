import type { TimelineEvent, TimelineKind } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { type Icon, IconCircleCheck, IconCircleDot, IconFlag, IconGavel, IconHourglass, IconMessageCheck, IconPlayerPlay, IconPlayerStop, IconRefresh, IconUserCheck, IconUserPlus } from "@tabler/icons-react";
import { dayKey } from "@core/format";
/** How each kind of moment is marked: its colour and its picture. */
export const MOMENT_MARKS: Readonly<Record<TimelineKind, { readonly colour: string; readonly icon: Icon }>> = {
  [TIMELINE_KINDS.start]: { colour: "gray", icon: IconPlayerPlay },
  [TIMELINE_KINDS.itemStarted]: { colour: "blue", icon: IconCircleDot },
  [TIMELINE_KINDS.itemFinished]: { colour: "teal", icon: IconCircleCheck },
  [TIMELINE_KINDS.agentJoined]: { colour: "indigo", icon: IconUserPlus },
  [TIMELINE_KINDS.agentEnded]: { colour: "indigo", icon: IconUserCheck },
  [TIMELINE_KINDS.itemStopped]: { colour: "orange", icon: IconPlayerStop },
  [TIMELINE_KINDS.usageLimit]: { colour: "yellow", icon: IconHourglass },
  [TIMELINE_KINDS.revival]: { colour: "yellow", icon: IconRefresh },
  [TIMELINE_KINDS.decisionParked]: { colour: "grape", icon: IconGavel },
  [TIMELINE_KINDS.decisionAnswered]: { colour: "grape", icon: IconMessageCheck },
  [TIMELINE_KINDS.clockOut]: { colour: "gray", icon: IconFlag },
};

/** The moments grouped under the day each falls on, in the order they came. */
export const byDay = <T extends Pick<TimelineEvent, "at">>(events: readonly T[]): readonly { readonly day: string; readonly events: readonly T[] }[] => {
  const days = new Map<string, T[]>();
  for (const event of events) {
    const key = dayKey(event.at);
    const day = days.get(key);
    if (day === undefined) days.set(key, [event]);
    else day.push(event);
  }
  return [...days].map(([day, grouped]) => ({ day, events: grouped }));
};
