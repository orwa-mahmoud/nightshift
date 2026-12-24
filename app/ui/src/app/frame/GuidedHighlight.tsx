import { HIGHLIGHT_PARAM } from "@contracts/delegation";
import { GUIDE_TARGET_ATTRIBUTE } from "@shared/delegation/guidance";
import { useEffect, useRef } from "react";
import { useLocation } from "react-router";

/** The mark an element carries while a destination highlights it. */
export const GUIDED_ATTRIBUTE = "data-guided";

/** The element a guide target names; null while the page has not drawn it. */
const elementOf = (target: string): Element | null => document.querySelector(`[${GUIDE_TARGET_ATTRIBUTE}="${CSS.escape(target)}"]`);

const show = (element: Element): void => { element.scrollIntoView({ block: "center" }); };

const targetOf = (search: string): string | null => new URLSearchParams(search).get(HIGHLIGHT_PARAM);

/**
 * Highlights what a destination's path names, in this window only: the element whose guide target
 * the path's highlight query names, once the page has drawn it, scrolled into view. A page drawn
 * later, as a lazy one is, is watched for until it shows the element or the place changes. Asked
 * for the place already open, it scrolls there again.
 */
export const GuidedHighlight = () => {
  const location = useLocation();
  const target = targetOf(location.search);
  useEffect(() => {
    if (target === null) return undefined;
    let marked: Element | null = null;
    const mark = (): boolean => {
      const found = elementOf(target);
      if (found === null) return false;
      found.setAttribute(GUIDED_ATTRIBUTE, "true");
      show(found);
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
  const address = `${location.pathname}${location.search}`;
  const last = useRef<string | null>(null);
  useEffect(() => {
    const isSamePlace = last.current === address;
    last.current = address;
    const element = isSamePlace && target !== null ? elementOf(target) : null;
    if (element !== null) show(element);
  }, [location.key, address, target]);
  return null;
};
