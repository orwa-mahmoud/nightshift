import { HIGHLIGHT_PARAM } from "@contracts/delegation";
import { GUIDE_TARGET_ATTRIBUTE } from "@shared/delegation/guidance";
import { useEffect } from "react";
import { useLocation } from "react-router";

/** The mark an element carries while a destination highlights it. */
export const GUIDED_ATTRIBUTE = "data-guided";

const targetOf = (search: string): string | null => new URLSearchParams(search).get(HIGHLIGHT_PARAM);

/**
 * Highlights what a destination's path names, in this window only: the element whose guide target
 * the path's highlight query names, once the page has drawn it, scrolled into view. A page drawn
 * later, as a lazy one is, is watched for until it shows the element or the place changes.
 */
export const GuidedHighlight = () => {
  const location = useLocation();
  const target = targetOf(location.search);
  useEffect(() => {
    if (target === null) return undefined;
    const selector = `[${GUIDE_TARGET_ATTRIBUTE}="${CSS.escape(target)}"]`;
    let marked: Element | null = null;
    const mark = (): boolean => {
      const found = document.querySelector(selector);
      if (found === null) return false;
      found.setAttribute(GUIDED_ATTRIBUTE, "true");
      found.scrollIntoView({ block: "center" });
      marked = found;
      return true;
    };
    if (mark()) return () => { marked?.removeAttribute(GUIDED_ATTRIBUTE); };
    const watcher = new MutationObserver(() => { if (mark()) watcher.disconnect(); });
    watcher.observe(document.body, { childList: true, subtree: true });
    return () => {
      watcher.disconnect();
      marked?.removeAttribute(GUIDED_ATTRIBUTE);
    };
  }, [target, location.pathname]);
  return null;
};
