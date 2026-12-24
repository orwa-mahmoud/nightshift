import type { DestinationKind } from "@contracts/delegation";
import { HIGHLIGHT_PARAM } from "@contracts/delegation";
import { useEffect, useRef, useState } from "react";
import { useLocation, useSearchParams } from "react-router";

/** What became of the record an address names: opened, not looked for here or not read yet, or looked for and not there. */
export const NAMED = { opened: "opened", unread: "unread", gone: "gone" } as const;
export type Named = (typeof NAMED)[keyof typeof NAMED];

/**
 * Opens the record a link to this page names, such as `?highlight=receipt:01-write-it`. `open`
 * says what became of it, and may change the page's other choices in `params` on the way; the
 * address then names it no more, so closing the record or another choice never opens it again.
 * Answers with what lets go of the name while the record is gone, null otherwise.
 */
export const useNamedRecord = (open: (kind: DestinationKind, id: string, params: URLSearchParams) => Named): (() => void) | null => {
  const [params, setParams] = useSearchParams();
  const { key } = useLocation();
  /** The visit whose record is open already, while its address still names it. */
  const opened = useRef<string | null>(null);
  const [gone, setGone] = useState<string | null>(null);
  const named = params.get(HIGHLIGHT_PARAM);
  const nameless = (from: URLSearchParams): URLSearchParams => {
    from.delete(HIGHLIGHT_PARAM);
    return from;
  };
  useEffect(() => {
    if (named === null || opened.current === key) return;
    const at = named.indexOf(":");
    const next = new URLSearchParams(params);
    const became = open(named.slice(0, at) as DestinationKind, named.slice(at + 1), next);
    setGone(became === NAMED.gone ? named : null);
    if (became !== NAMED.opened) return;
    opened.current = key;
    setParams(nameless(next), { replace: true });
  });
  return named !== null && gone === named ? () => { setParams((now) => nameless(new URLSearchParams(now)), { replace: true }); } : null;
};
