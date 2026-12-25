import { useCallback, useEffect, useRef } from "react";

/**
 * Whether the part of the screen that uses it is still shown, asked when an answer comes. A person who
 * went to another page while they waited is left there, not taken to where the answer leads.
 */
export const useShown = (): (() => boolean) => {
  const shown = useRef(false);
  useEffect(() => {
    shown.current = true;
    return () => { shown.current = false; };
  }, []);
  return useCallback(() => shown.current, []);
};
