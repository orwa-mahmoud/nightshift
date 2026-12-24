import { DESTINATION_KINDS, type DestinationKind } from "@contracts/delegation";
import type { CarriedKind, CarriedRecord, ShiftDetail } from "@contracts/shifts";
import { CARRIED_KINDS, ITEM_STATES } from "@contracts/shifts";
import { type ProjectTab, projectRecordPath, projectTabPath } from "@shared/project-tabs";

/** The project's list that holds each kind of moved record, and what a link to one names there. */
const PLACES: Readonly<Record<CarriedKind, { readonly tab: ProjectTab; readonly names: DestinationKind }>> = {
  [CARRIED_KINDS.item]: { tab: "drafts", names: DESTINATION_KINDS.draft },
  [CARRIED_KINDS.decision]: { tab: "decisions", names: DESTINATION_KINDS.decision },
  [CARRIED_KINDS.snag]: { tab: "findings", names: DESTINATION_KINDS.finding },
};

/** The project's list a moved record is in now. */
export const tabOf = (record: CarriedRecord): ProjectTab => PLACES[record.kind].tab;

/** The link to a moved record where it is now: open in its list, or the list alone for one without an id. */
export const movedPath = (projectId: string, record: CarriedRecord): string => {
  const { tab, names } = PLACES[record.kind];
  return record.recordId === null ? projectTabPath(projectId, tab) : projectRecordPath(projectId, tab, names, record.recordId);
};

/** The draft each moved item of an archived shift became, by the item's id. */
export const movedItems = (shift: Pick<ShiftDetail, "carried">): ReadonlyMap<string, CarriedRecord> =>
  new Map(shift.carried.flatMap((record) => (record.itemId === null ? [] : [[record.itemId, record] as const])));

/** The decisions an archived shift left to its project, each by the id it has there. */
export const movedDecisions = (shift: Pick<ShiftDetail, "carried">): ReadonlyMap<string, CarriedRecord> =>
  new Map(shift.carried.flatMap((record) => (record.kind !== CARRIED_KINDS.decision || record.recordId === null ? [] : [[record.recordId, record] as const])));

/** How many items became drafts, and how many of the shift's open and stopped ones did not. */
export const countMoved = (shift: Pick<ShiftDetail, "carried" | "items" | "open" | "stopped">): Readonly<Record<"moved" | "open" | "stopped", number>> => {
  const drafts = movedItems(shift);
  const moved = shift.items.filter((item) => drafts.has(item.id));
  const stopped = moved.filter((item) => item.state === ITEM_STATES.stopped).length;
  return { moved: moved.length, open: shift.open - (moved.length - stopped), stopped: shift.stopped - stopped };
};
