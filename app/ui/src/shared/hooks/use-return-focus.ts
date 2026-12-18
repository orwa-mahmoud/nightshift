import { useLayoutEffect, useRef } from "react";

/**
 * Gives the focus back to what held it when `opened` turned true, once it turns false again: the
 * button that opened a panel, a dialog, a drawer or a form in place. It returns only when the closing
 * left the focus with nothing, or where it was when the close began, so a close that moved the focus
 * on keeps it. The opener is kept for as long as `opened` stays true, so a surface that swaps one
 * container for another while open still returns to it. When the opener itself left the page while
 * open, `fallback` names the control that stands in its place once closed.
 */
export const useReturnFocus = (opened: boolean, fallback?: () => HTMLElement | null): void => {
  const opener = useRef<HTMLElement | null>(null);
  const instead = useRef(fallback);
  useLayoutEffect(() => { instead.current = fallback; });
  useLayoutEffect(() => {
    if (opened) {
      const active = document.activeElement;
      if (opener.current === null && active instanceof HTMLElement && active !== document.body) opener.current = active;
      return undefined;
    }
    const kept = opener.current;
    opener.current = null;
    if (kept === null) return undefined;
    const atClose = document.activeElement;
    // After the closing render, once the closed surface has let go of the focus.
    const timeout = window.setTimeout(() => {
      const now = document.activeElement;
      if (now !== null && now !== document.body && now !== atClose) return;
      const back = kept.isConnected ? kept : (instead.current?.() ?? null);
      back?.focus({ preventScroll: true });
    });
    return () => { window.clearTimeout(timeout); };
  }, [opened]);
};
