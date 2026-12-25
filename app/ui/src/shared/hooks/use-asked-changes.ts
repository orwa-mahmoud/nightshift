import { useMutation, useMutationState } from "@tanstack/react-query";
import { usePendingCall } from "./use-pending-call";

/**
 * Sends the changes a person makes to one record, one after the other, and says what they asked for
 * until each is done. A list is sent whole, so a field that shows `asked` over what the record holds
 * adds to a change still on its way instead of leaving it out. `send` ends once the record is read again.
 */
export const useAskedChanges = <Change extends object>(place: string, id: string, send: (change: Change) => Promise<unknown>) => {
  const { run, pending, error } = usePendingCall(place);
  const mutationKey = [place, id];
  const { mutateAsync } = useMutation({ mutationKey, scope: { id: mutationKey.join(":") }, mutationFn: send });
  const waiting = useMutationState({ filters: { mutationKey, status: "pending" }, select: ({ state }) => state.variables as Change });
  const asked = waiting.reduce<Partial<Change>>((all, change) => ({ ...all, ...change }), {});
  return { change: (change: Change) => run(() => mutateAsync(change)), asked, pending, error };
};
