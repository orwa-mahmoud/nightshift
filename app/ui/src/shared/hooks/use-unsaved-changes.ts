import { useEffect } from "react";
import { useBlocker } from "react-router";

/**
 * While `dirty`, leaving the page asks first: the router's navigation is held for the person's
 * answer, and closing the tab gets the browser's own warning.
 */
export const useUnsavedChanges = (dirty: boolean) => {
  const blocker = useBlocker(({ currentLocation, nextLocation }) => dirty && currentLocation.pathname !== nextLocation.pathname);
  useEffect(() => {
    if (!dirty) return undefined;
    const warn = (event: BeforeUnloadEvent): void => {
      event.preventDefault();
    };
    window.addEventListener("beforeunload", warn);
    return () => { window.removeEventListener("beforeunload", warn); };
  }, [dirty]);
  return blocker;
};
