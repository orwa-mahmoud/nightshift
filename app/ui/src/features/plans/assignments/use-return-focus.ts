import { useEffect, useRef } from "react";

/**
 * Where the keyboard goes once an entry is taken out of a list and its own button with it: to the
 * list, as soon as it stands without the entry.
 */
export const useReturnFocus = (busy: boolean) => {
  const list = useRef<HTMLDivElement>(null);
  const asked = useRef(false);
  useEffect(() => {
    if (busy || !asked.current) return;
    asked.current = false;
    list.current?.focus();
  }, [busy]);
  return { list, askFocus: () => { asked.current = true; } };
};
