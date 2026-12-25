import { agentsActHere } from "../acting-screen";

/** How long a window the person is not in leaves an answer to the one they are in, where they can stop it. */
const LEAVE_MS = 500;

/**
 * Whether this window is the one to read `key` aloud, of all those that show it: the one the person
 * is in, or else the first to ask. Always true in a browser whose windows cannot ask one another.
 */
export const isReadHere = async (key: string): Promise<boolean> => {
  if (!("locks" in navigator)) return true;
  if (!agentsActHere()) await new Promise((resolve) => { setTimeout(resolve, LEAVE_MS); });
  return new Promise((resolve, reject) => {
    navigator.locks
      .request(`nightshift.read.${key}`, { ifAvailable: true }, (lock) => {
        resolve(lock !== null);
        // Held while the window is open, since another one may come to the answer once it has been read.
        return lock === null ? undefined : new Promise(() => undefined);
      })
      .catch(reject);
  });
};
