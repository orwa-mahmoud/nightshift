import type { LeaveReason, TimelineEvent, TimelineKind } from "@contracts/timeline";
import { TIMELINE_KINDS } from "@contracts/timeline";
import { type Icon, IconAlertTriangle, IconArrowBackUp, IconArrowRight, IconChecks, IconCircleCheck, IconCircleDot, IconFlag, IconGavel, IconHourglass, IconMessageCheck, IconPencil, IconPlayerPlay, IconPlayerStop, IconPlus, IconRefresh, IconTrash, IconUserCheck, IconUserMinus, IconUserPlus, IconX } from "@tabler/icons-react";
import { dayKey } from "@core/format";

/** How a moment is marked: its colour and its picture. */
export interface Mark {
  readonly colour: string;
  readonly icon: Icon;
}

const KIND_MARKS: Readonly<Record<TimelineKind, Mark>> = {
  [TIMELINE_KINDS.start]: { colour: "gray", icon: IconPlayerPlay },
  [TIMELINE_KINDS.itemStarted]: { colour: "blue", icon: IconCircleDot },
  [TIMELINE_KINDS.itemFinished]: { colour: "teal", icon: IconCircleCheck },
  [TIMELINE_KINDS.itemClosed]: { colour: "teal", icon: IconChecks },
  [TIMELINE_KINDS.itemTakenBack]: { colour: "gray", icon: IconArrowBackUp },
  [TIMELINE_KINDS.itemAdded]: { colour: "blue", icon: IconPlus },
  [TIMELINE_KINDS.itemChanged]: { colour: "blue", icon: IconPencil },
  [TIMELINE_KINDS.itemMoved]: { colour: "indigo", icon: IconArrowRight },
  [TIMELINE_KINDS.itemRemoved]: { colour: "gray", icon: IconTrash },
  [TIMELINE_KINDS.agentJoined]: { colour: "indigo", icon: IconUserPlus },
  [TIMELINE_KINDS.agentEnded]: { colour: "indigo", icon: IconUserCheck },
  [TIMELINE_KINDS.itemStopped]: { colour: "orange", icon: IconPlayerStop },
  [TIMELINE_KINDS.usageLimit]: { colour: "yellow", icon: IconHourglass },
  [TIMELINE_KINDS.revival]: { colour: "yellow", icon: IconRefresh },
  [TIMELINE_KINDS.decisionParked]: { colour: "grape", icon: IconGavel },
  [TIMELINE_KINDS.decisionAnswered]: { colour: "grape", icon: IconMessageCheck },
  [TIMELINE_KINDS.clockOut]: { colour: "gray", icon: IconFlag },
};
const LIST_CHANGES: ReadonlySet<TimelineKind> = new Set([TIMELINE_KINDS.itemAdded, TIMELINE_KINDS.itemChanged, TIMELINE_KINDS.itemMoved, TIMELINE_KINDS.itemRemoved]);
/** Whether a moment is a change of the shift's list, whose own words are who made it. */
export const isListChange = (kind: TimelineKind): boolean => LIST_CHANGES.has(kind);

/** An agent that left its item before it was done, by why it left. */
const LEFT_MARKS: Readonly<Record<LeaveReason, Mark>> = {
  crashed: { colour: "red", icon: IconAlertTriangle },
  stuck: { colour: "orange", icon: IconAlertTriangle },
  "out-of-usage": { colour: "yellow", icon: IconHourglass },
  "signed-out": { colour: "orange", icon: IconUserMinus },
  "taken-off": { colour: "gray", icon: IconUserMinus },
};
/** One that failed and gave no reason. */
const FAILED_MARK: Mark = { colour: "red", icon: IconX };

export const markOfMoment = ({ kind, left, failed }: Pick<TimelineEvent, "kind" | "left" | "failed">): Mark => {
  if (left !== null) return LEFT_MARKS[left];
  return failed ? FAILED_MARK : KIND_MARKS[kind];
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
