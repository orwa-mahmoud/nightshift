import { ACTION_KINDS } from "@contracts/catalog";
import { requiredTextArgument } from "@shared/catalog/arguments";
import { ITEM, PARTS, partsOf, PLACE, refOf, REVISION, revisionOf, TITLE } from "@shared/items/arguments";
import { NEW_PLAN_ARGUMENT, planMeant } from "@shared/plans/plan-argument";
import { useQueryClient } from "@tanstack/react-query";
import { editShift, sendShiftItem } from "./api";
import { SHIFT_ITEM_ACTIONS } from "./item-changes";
import { type Arguments, itemsTold, useListAction } from "./use-list-action";

const TAKE_OFF = { type: "boolean", description: "Whether the agent that works on the item now is stopped first. Only once the person agreed to that; left out, an item somebody works on stays where it is." } as const;

const takeOffOf = (args: Arguments) => (args.takeOff === true ? { takeOff: true } : {});

/** What a click and a conversation do with the items of a shift that runs or is paused, on every page. */
export const ItemActions = () => {
  const client = useQueryClient();
  useListAction(SHIFT_ITEM_ACTIONS.add, ACTION_KINDS.write, "Add an item to a shift that runs or is paused, last or at a place after its done items.", { title: TITLE, ...PARTS, place: PLACE }, ["title"], (projectId, shiftId, args) =>
    editShift(projectId, shiftId, { ...partsOf(args), op: "add", title: requiredTextArgument(args, "title"), ...(args.place === undefined ? {} : { place: Number(args.place) }) }), itemsTold);
  useListAction(SHIFT_ITEM_ACTIONS.change, ACTION_KINDS.write, "Change an open item of a shift that runs or is paused: only the parts named. A part left out stays, an empty one is taken off. An agent that works on it reads the change at its next step.", { item: ITEM, title: TITLE, ...PARTS, revision: REVISION }, ["item"], (projectId, shiftId, args) =>
    editShift(projectId, shiftId, { ...partsOf(args), ...revisionOf(args), op: "change", item: refOf(args.item) }), itemsTold);
  useListAction(SHIFT_ITEM_ACTIONS.move, ACTION_KINDS.write, "Move an open item of a shift that runs or is paused to another place in its order.", { item: ITEM, place: PLACE }, ["item", "place"], (projectId, shiftId, args) =>
    editShift(projectId, shiftId, { op: "move", item: refOf(args.item), place: Number(args.place) }), itemsTold);
  useListAction(SHIFT_ITEM_ACTIONS.remove, ACTION_KINDS.destructive, "Take an open item out of a shift that runs or is paused, with everything it says.", { item: ITEM, revision: REVISION, takeOff: TAKE_OFF }, ["item"], (projectId, shiftId, args) =>
    editShift(projectId, shiftId, { ...revisionOf(args), ...takeOffOf(args), op: "remove", item: refOf(args.item) }), itemsTold);
  useListAction(
    SHIFT_ITEM_ACTIONS.send,
    ACTION_KINDS.write,
    "Move an open item of a shift that runs or is paused out of it: into a draft with draft, or into a plan that waits by its name; with newPlan, into a new plan.",
    { item: ITEM, draft: { type: "boolean", description: "Whether it becomes a draft." }, to: { type: "string", description: "The plan's name." }, newPlan: NEW_PLAN_ARGUMENT, takeOff: TAKE_OFF },
    ["item"],
    async (projectId, shiftId, args) => {
      const item = { item: refOf(args.item), ...takeOffOf(args) };
      if (args.draft === true) return sendShiftItem(projectId, shiftId, { ...item, draft: true });
      const plan = await planMeant(client, projectId, requiredTextArgument(args, "to"), args.newPlan);
      return sendShiftItem(projectId, shiftId, { ...item, ...(args.newPlan === true ? { newPlan: plan } : { to: plan }) });
    },
    itemsTold,
  );
  return null;
};
