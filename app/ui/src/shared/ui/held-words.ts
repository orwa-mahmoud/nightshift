import { useEffect } from "react";

/** The forms open now that hold words not saved yet; true for one that goes away with its page. */
const holding = new Map<object, boolean>();

/** The browser asks before the tab closes or loads again, which would take the words of every form with it. */
const askFirst = (event: BeforeUnloadEvent): void => { event.preventDefault(); };

/** Whether the page on screen holds words that going to another one would lose. */
export const isPageHoldingWords = (): boolean => [...holding.values()].includes(true);

/**
 * Says that a form holds words the person has not saved, for as long as `holds` is true: they are
 * asked before a move to another page, or closing the tab, loses them. With `overPages`, for a form
 * that lies over every page, only closing the tab does.
 */
export const useHeldWords = (holds: boolean, { overPages = false }: { readonly overPages?: boolean } = {}): void => {
  useEffect(() => {
    if (!holds) return undefined;
    const form = {};
    if (holding.size === 0) window.addEventListener("beforeunload", askFirst);
    holding.set(form, !overPages);
    return () => {
      holding.delete(form);
      if (holding.size === 0) window.removeEventListener("beforeunload", askFirst);
    };
  }, [holds, overPages]);
};
