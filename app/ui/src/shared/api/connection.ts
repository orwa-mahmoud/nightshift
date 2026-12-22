import { HTTP_STATUS } from "@contracts/api";
import { SETTINGS_PATHS } from "@contracts/settings";
import { useSyncExternalStore } from "react";
import { onSignedIn, sessionHeaders } from "./session";

/** How the page stands with the app behind it: it answers, it stopped, or it started again and does not know this browser yet. */
export const CONNECTION = { up: "up", down: "down", signedOut: "signed-out" } as const;
export type Connection = (typeof CONNECTION)[keyof typeof CONNECTION];

/** How often the page asks again whether the app is back. */
const ASK_AGAIN_MS = 2000;

let state: Connection = CONNECTION.up;
let asking: ReturnType<typeof setTimeout> | undefined;
const listeners = new Set<() => void>();

const become = (next: Connection): void => {
  if (state === next) return;
  state = next;
  for (const listener of listeners) listener();
};

const ask = async (): Promise<Connection> => {
  try {
    const answer = await fetch(SETTINGS_PATHS.settings, { headers: sessionHeaders() });
    return answer.status === HTTP_STATUS.unauthorized ? CONNECTION.signedOut : CONNECTION.up;
  } catch {
    // No answer is the answer here: the app is not running.
    return CONNECTION.down;
  }
};

/** Asks the app whether it is there, now and until it answers this browser again. One lost call changes nothing by itself. */
export const checkConnection = (): void => {
  if (asking !== undefined) return;
  const turn = (): void => {
    void ask().then((found) => {
      become(found);
      asking = found === CONNECTION.up ? undefined : setTimeout(turn, ASK_AGAIN_MS);
    });
  };
  asking = setTimeout(turn, 0);
};

// Another tab opened the app's new link: this one is signed in with it.
onSignedIn(checkConnection);

const subscribe = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};

export const useConnection = (): Connection => useSyncExternalStore(subscribe, () => state);
