import type { QueryClient, QueryKey } from "@tanstack/react-query";

/**
 * Shows what a change answered in place of what was read before it. A read still on its way began before
 * the change, and would put the old state back when it lands: it is dropped, and made again in its place.
 */
export const takeAnswer = (client: QueryClient, queryKey: QueryKey, answer: unknown): void => {
  const own = { queryKey, exact: true };
  const reading = client.isFetching(own) > 0;
  void client.cancelQueries(own);
  client.setQueryData(queryKey, answer);
  if (reading) void client.invalidateQueries(own);
};
