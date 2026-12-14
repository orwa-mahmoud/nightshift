import { reportUnexplained } from "@shared/api/failure";
import { useCallback, useState } from "react";

/**
 * Runs one call for a click and keeps its outcome for the part of the screen that made it: pending
 * while it runs, and the error it failed with afterwards. A refusal the server explained is the
 * person's to read; anything else also goes to the log, under `place`.
 */
export const usePendingCall = (place: string) => {
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const run = useCallback(
    async (call: () => Promise<unknown>): Promise<boolean> => {
      setPending(true);
      setError(null);
      try {
        await call();
        return true;
      } catch (cause) {
        reportUnexplained(cause, place);
        setError(cause);
        return false;
      } finally {
        setPending(false);
      }
    },
    [place],
  );
  const clear = useCallback(() => { setError(null); }, []);
  return { run, pending, error, clear };
};
