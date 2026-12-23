import { useCallback, useState } from "react";

/** Whether some of an element's words are cut off, at the end of a line or of its last one. */
export const useCut = (): readonly [(element: HTMLElement | null) => (() => void) | undefined, boolean] => {
  const [isCut, setIsCut] = useState(false);
  const watch = useCallback((element: HTMLElement | null) => {
    if (element === null) return undefined;
    const sizes = new ResizeObserver(() => { setIsCut(element.scrollWidth > element.clientWidth + 1 || element.scrollHeight > element.clientHeight + 1); });
    sizes.observe(element);
    return () => { sizes.disconnect(); };
  }, []);
  return [watch, isCut];
};
