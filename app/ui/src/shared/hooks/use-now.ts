import { SECOND_MS } from "@core/time";
import { useEffect, useState } from "react";

/** The time now, ticking each second while `ticking`. */
export const useNow = (ticking: boolean): number => {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!ticking) return undefined;
    const timer = window.setInterval(() => { setNow(Date.now()); }, SECOND_MS);
    return () => { window.clearInterval(timer); };
  }, [ticking]);
  return now;
};
