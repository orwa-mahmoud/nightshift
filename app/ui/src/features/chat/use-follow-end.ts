import { type RefObject, useCallback, useEffect, useRef, useState } from "react";

/** How close to the end still counts as reading the end, in pixels. */
const NEAR_END = 80;

interface FollowEnd {
  readonly viewport: RefObject<HTMLDivElement | null>;
  readonly content: RefObject<HTMLDivElement | null>;
  /** Whether the person scrolled away from the end. */
  readonly away: boolean;
  readonly onScroll: () => void;
  readonly toEnd: () => void;
}

/**
 * Keeps the end of a conversation in view as it grows, for as long as the person reads there. Once
 * they scroll up it stays where they are, and `toEnd` takes them back. Another conversation, named by
 * `of`, opens at its end.
 */
export const useFollowEnd = (of: string | null): FollowEnd => {
  const viewport = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const following = useRef(true);
  const lastTop = useRef(0);
  const [away, setAway] = useState(false);
  const toEnd = useCallback(() => {
    following.current = true;
    setAway(false);
    if (viewport.current !== null) viewport.current.scrollTop = viewport.current.scrollHeight;
  }, []);
  const onScroll = useCallback(() => {
    const box = viewport.current;
    if (box === null) return;
    const near = box.scrollHeight - box.scrollTop - box.clientHeight < NEAR_END;
    // Only a scroll upward leaves the end; growth below, before it is followed, does not.
    if (near) following.current = true;
    else if (box.scrollTop < lastTop.current) following.current = false;
    lastTop.current = box.scrollTop;
    setAway(!following.current);
  }, []);
  useEffect(() => {
    toEnd();
    const [box, inner] = [viewport.current, content.current];
    if (box === null || inner === null) return undefined;
    const grown = new ResizeObserver(() => { if (following.current) toEnd(); });
    grown.observe(box);
    grown.observe(inner);
    return () => { grown.disconnect(); };
  }, [of, toEnd]);
  return { viewport, content, away, onScroll, toEnd };
};
