import { useCallback, useEffect, useRef } from "react";

/**
 * `act` for as long as the part of the screen that uses it is shown. An answer that comes after the
 * person closed a form then does nothing to the one they opened since.
 */
export const useWhileShown = <Args extends readonly unknown[]>(act: (...args: Args) => void): ((...args: Args) => void) => {
  const latest = useRef<typeof act | null>(null);
  useEffect(() => {
    latest.current = act;
    return () => { latest.current = null; };
  }, [act]);
  return useCallback((...args: Args) => { latest.current?.(...args); }, []);
};
