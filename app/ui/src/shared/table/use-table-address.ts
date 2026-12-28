import type { UrlStateAdapter } from "@adapttable/mantine";
import type { SortDirection } from "@adapttable/react/features";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { useLayoutEffect, useState } from "react";
import { reversed, SORT_ASCENDING, SORT_DESCENDING } from "./row-order";

/** The name a page's own table keeps the words searched for under. */
export const SEARCH_PARAM = "q";
/** The names a table keeps the column it is sorted by, and which way, under. */
const COLUMN_PARAM = "sortBy";
const DIRECTION_PARAM = "sortDir";

/** The search of an address as a table reads and writes it, and the way a new one reaches the table. */
const tableAddress = (first: string) => {
  let now = first;
  /** What the table wrote and the router has not drawn yet, oldest first. */
  let sent: string[] = [];
  /** The way to the router; none once the table has left the page, whose address is no longer its own to write. */
  let send: ((search: string, isStep: boolean) => void) | null = null;
  const listeners = new Set<() => void>();
  const tell = () => { for (const listener of listeners) listener(); };
  const adapter: UrlStateAdapter = {
    getSearch: () => now,
    setSearch: (search, options) => {
      const next = new URLSearchParams(search).toString();
      if (next === now || send === null) return;
      now = next;
      sent.push(next);
      send(next, options?.push === true);
      tell();
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
  };
  return {
    adapter,
    sendWith: (way: typeof send) => { send = way; },
    /** Takes the address the router drew. One the table wrote and has since changed again is old news. */
    arrive: (search: string) => {
      const at = sent.indexOf(search);
      if (at >= 0) {
        sent = sent.slice(at + 1);
        return;
      }
      sent = [];
      if (search === now) return;
      now = search;
      tell();
    },
  };
};

/** The order a list opens in, until a head is pressed. */
export interface StartOrder {
  readonly column: string;
  readonly direction: SortDirection;
  /** The columns the list can be sorted by: an order by any other, as another list of the page left it, is not its own. */
  readonly columns: readonly string[];
  /** The order in a few words, said beside the list's title while it holds. */
  readonly note: string;
}

/** The address with the order a list starts in, where it names none of the list's own. */
const startingIn = (params: URLSearchParams, start: StartOrder | undefined): URLSearchParams => {
  if (start === undefined || start.columns.includes(params.get(COLUMN_PARAM) ?? "")) return params;
  const filled = new URLSearchParams(params);
  filled.set(COLUMN_PARAM, start.column);
  filled.set(DIRECTION_PARAM, start.direction);
  return filled;
};

/**
 * Where a table keeps its sorting, search and filters: the page's address, read and written through
 * the router as the page's own choices are. A choice of the page then never drops one of the table,
 * nor the other way round, and Back, a link or the page's Clear reach the table.
 */
export const useTableAddress = (start?: StartOrder): UrlStateAdapter => {
  const [params, change] = useAddressParams();
  const search = startingIn(params, start).toString();
  const [address] = useState(() => tableAddress(search));
  useLayoutEffect(() => {
    address.sendWith((next, isStep) => {
      const chosen = new URLSearchParams(next);
      // Letting go of the order it starts in turns it round, or a press on its head would change nothing.
      if (start !== undefined && chosen.get(COLUMN_PARAM) === null) {
        chosen.set(COLUMN_PARAM, start.column);
        chosen.set(DIRECTION_PARAM, reversed(start.direction));
      }
      change(() => chosen, { replace: !isStep });
    });
    return () => { address.sendWith(null); };
  }, [address, change, start]);
  useLayoutEffect(() => { address.arrive(search); }, [address, search]);
  return address.adapter;
};

/** The order of a list a page sorts itself: the column that shows it, which way, and what a press on a head asks for. */
export interface PageOrder {
  readonly column: string;
  readonly direction: SortDirection;
  readonly onChange: (column: string, direction: SortDirection) => void;
}

/**
 * Where a table keeps its choices when the page keeps the order: each stays with the table, but its
 * heads show the page's order and a press on one changes that. Several tables of one page, such as
 * its groups, are then always in one order. The page's list has one at all times, so where a table
 * would let go of the order it turns round.
 */
export const useOrderedAddress = (order: PageOrder | undefined): UrlStateAdapter => {
  const [own, setOwn] = useState("");
  const params = new URLSearchParams(own);
  if (order !== undefined) {
    params.set(COLUMN_PARAM, order.column);
    params.set(DIRECTION_PARAM, order.direction);
  }
  const search = params.toString();
  const [address] = useState(() => tableAddress(search));
  useLayoutEffect(() => {
    address.sendWith((next) => {
      const chosen = new URLSearchParams(next);
      const column = chosen.get(COLUMN_PARAM);
      const direction = chosen.get(DIRECTION_PARAM) === SORT_DESCENDING ? SORT_DESCENDING : SORT_ASCENDING;
      chosen.delete(COLUMN_PARAM);
      chosen.delete(DIRECTION_PARAM);
      setOwn(chosen.toString());
      if (order === undefined) return;
      if (column === null) order.onChange(order.column, reversed(order.direction));
      else if (column !== order.column || direction !== order.direction) order.onChange(column, direction);
    });
    return () => { address.sendWith(null); };
  }, [address, order]);
  useLayoutEffect(() => { address.arrive(search); }, [address, search]);
  return address.adapter;
};
