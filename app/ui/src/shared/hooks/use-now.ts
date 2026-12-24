import { SECOND_MS } from "@core/time";
import { useEffect, useState } from "react";

/** The time now, ticking `every` so many milliseconds, a second unless said, while `ticking`. */
export const useNow = (ticking: boolean, every: number = SECOND_MS): number => {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!ticking) return undefined;
    // The clock stood still while nothing was counted.
    setNow(Date.now());
    const timer = window.setInterval(() => { setNow(Date.now()); }, every);
    return () => { window.clearInterval(timer); };
  }, [ticking, every]);
  return now;
};
