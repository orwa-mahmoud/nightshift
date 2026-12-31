import { useListInHand } from "./context";

/** The item at a place of the list in hand, with the action that writes its role lines; with none, the list's own lines for every item. */
export const useRolesOf = (item: number | null) => {
  const { list, plan } = useListInHand();
  const ofItem = plan.items.find(({ number }) => number === item);
  if (ofItem === undefined) return { ofItem, action: list.actions.roles, target: list.on };
  if (list.actions.itemRoles === null) throw new Error("the items of this list are not given agents of their own");
  return { ofItem, action: list.actions.itemRoles, target: { ...list.on, item: ofItem.id ?? ofItem.number } };
};
