import { useEffect, useRef, useState } from "react";

/** How long something that just changed stays marked. */
const MARKED_MS = 1_800;

/** Whether `value` changed a moment ago while it was on screen, so the page shows where a change landed. */
export const useFresh = (value: string): boolean => {
  const before = useRef(value);
  const [fresh, setFresh] = useState(false);
  useEffect(() => {
    if (before.current === value) return undefined;
    before.current = value;
    setFresh(true);
    const timer = window.setTimeout(() => { setFresh(false); }, MARKED_MS);
    return () => { window.clearTimeout(timer); };
  }, [value]);
  return fresh;
};
