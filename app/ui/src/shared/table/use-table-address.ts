import type { UrlStateAdapter } from "@adapttable/mantine";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { useLayoutEffect, useState } from "react";

/** The name a page's own table keeps the words searched for under. */
export const SEARCH_PARAM = "q";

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

/**
 * Where a table keeps its sorting, search and filters: the page's address, read and written through
 * the router as the page's own choices are. A choice of the page then never drops one of the table,
 * nor the other way round, and Back, a link or the page's Clear reach the table.
 */
export const useTableAddress = (): UrlStateAdapter => {
  const [params, change] = useAddressParams();
  const search = params.toString();
  const [address] = useState(() => tableAddress(search));
  useLayoutEffect(() => {
    address.sendWith((next, isStep) => { change(() => new URLSearchParams(next), { replace: !isStep }); });
    return () => { address.sendWith(null); };
  }, [address, change]);
  useLayoutEffect(() => { address.arrive(search); }, [address, search]);
  return address.adapter;
};
