import { createContext, useContext, useEffect } from "react";

/** What a form goes away with: another part of its page, another page, or only the browser's tab. */
export const GONE_WITH = { part: "part", page: "page", tab: "tab" } as const;
type GoneWith = (typeof GONE_WITH)[keyof typeof GONE_WITH];

/** What the forms under it go away with. A page with parts says which of its forms stay beside every part. */
export const FormsGoWith = createContext<GoneWith>(GONE_WITH.part);

/** The forms open now that hold words not saved yet, each with what it goes away with. */
const holding = new Map<object, GoneWith>();

/** The browser asks before the tab closes or loads again, which would take the words of every form with it. */
const askFirst = (event: BeforeUnloadEvent): void => { event.preventDefault(); };

/** Whether showing another part of the page, or with `page` another page, would lose words. */
export const wouldLoseWords = (move: typeof GONE_WITH.part | typeof GONE_WITH.page): boolean =>
  [...holding.values()].some((goneWith) => goneWith === GONE_WITH.part || goneWith === move);

/**
 * Says that a form holds words the person has not saved, for as long as `holds` is true: they are
 * asked before a move in the app, or closing the tab, loses them.
 */
export const useHeldWords = (holds: boolean): void => {
  const goneWith = useContext(FormsGoWith);
  useEffect(() => {
    if (!holds) return undefined;
    const form = {};
    if (holding.size === 0) window.addEventListener("beforeunload", askFirst);
    holding.set(form, goneWith);
    return () => {
      holding.delete(form);
      if (holding.size === 0) window.removeEventListener("beforeunload", askFirst);
    };
  }, [holds, goneWith]);
};
