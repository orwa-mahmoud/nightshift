import { ITEM_STATES, SHIFT_PLACES, SHIFT_STATES, type ShiftDetail, type ShiftItem } from "@contracts/shifts";
import type { ItemList } from "@shared/items/ItemEditor";
import type { EditedList, ListActions } from "@shared/plans/edited-list";
import type { AtWork } from "./at-work";

/** The catalog actions on the items of a started shift, as a click and a conversation name them. */
export const SHIFT_ITEM_ACTIONS = {
  add: "shift.add-item",
  change: "shift.change-item",
  move: "shift.move-item",
  remove: "shift.remove-item",
  send: "shift.item-to-plan",
} as const;

/** The same, for what stands above its items. An item of a started shift keeps the agents it was given. */
export const SHIFT_LIST_ACTIONS: ListActions = {
  gates: "shift.set-gates",
  section: "shift.set-section",
  opening: "shift.set-opening",
  moveSection: "shift.move-section",
  removeSection: "shift.remove-section",
  team: "shift.set-team",
  roles: "shift.set-roles",
  itemRoles: null,
  agent: "shift.set-agent",
  atOnce: "shift.set-builders-at-once",
  commits: "shift.set-commits",
};

/** The action that reads the contract, the gates and the agents of a shift. */
export const READ_CONTRACT = "shift.read-contract";

/** A started shift as the list its contract, its gates and its agents are changed on; null once nothing changes any more. */
export const shiftEdited = (projectId: string, shift: ShiftDetail): EditedList | null => (canChangeList(shift) ? { on: { projectId, shiftId: shift.id }, actions: SHIFT_LIST_ACTIONS } : null);

/** A started shift as the list its item form writes in. */
export const shiftList = (projectId: string, shiftId: string): ItemList => ({ add: SHIFT_ITEM_ACTIONS.add, change: SHIFT_ITEM_ACTIONS.change, on: { projectId, shiftId } });

/** Whether the shift's list can still change: it runs or is paused, and is no agent's own. */
export const canChangeList = ({ place, state, parentId, itemFields }: ShiftDetail): boolean =>
  itemFields !== undefined && parentId === null && place !== SHIFT_PLACES.filed && (state === SHIFT_STATES.armed || state === SHIFT_STATES.stopped);

/** Whether an item is still to be done: one that is done keeps its record. */
export const isToDo = ({ state, closing }: Pick<ShiftItem, "state" | "closing">): boolean => state === ITEM_STATES.open && closing === null;

/** Who works on the item now; empty for nobody. */
export const holdersOf = (work: AtWork, itemId: string) => work.agents.filter((agent) => agent.itemId === itemId);
