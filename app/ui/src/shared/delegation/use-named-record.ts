import type { DestinationKind } from "@contracts/delegation";
import { HIGHLIGHT_PARAM } from "@contracts/delegation";
import { useEffect, useRef } from "react";
import { useLocation, useSearchParams } from "react-router";

/**
 * Opens the record a link to this page names, such as `?highlight=receipt:01-write-it`. `open`
 * says whether it opened it, and may change the page's other choices in `params` on the way; the
 * address then names it no more, so closing the record or another choice never opens it again.
 */
export const useNamedRecord = (open: (kind: DestinationKind, id: string, params: URLSearchParams) => boolean): void => {
  const [params, setParams] = useSearchParams();
  const { key } = useLocation();
  /** The visit whose record is open already, while its address still names it. */
  const opened = useRef<string | null>(null);
  useEffect(() => {
    const named = params.get(HIGHLIGHT_PARAM);
    if (named === null || opened.current === key) return;
    const at = named.indexOf(":");
    const next = new URLSearchParams(params);
    if (!open(named.slice(0, at) as DestinationKind, named.slice(at + 1), next)) return;
    opened.current = key;
    next.delete(HIGHLIGHT_PARAM);
    setParams(next, { replace: true });
  });
};
