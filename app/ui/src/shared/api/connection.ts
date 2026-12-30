import { HTTP_STATUS } from "@contracts/api";
import { SETTINGS_PATHS } from "@contracts/settings";
import { Listeners } from "@core/listeners";
import { useSyncExternalStore } from "react";
import { onSignedIn, sessionHeaders } from "./session";

/** How the page stands with the app behind it: it answers, it stopped, or it started again and does not know this browser yet. */
export const CONNECTION = { up: "up", down: "down", signedOut: "signed-out" } as const;
export type Connection = (typeof CONNECTION)[keyof typeof CONNECTION];

/** How often the page asks again whether the app is back. */
const ASK_AGAIN_MS = 2000;
/** How soon it asks again while it is not known whether the app stopped. */
const ASK_SOON_MS = 700;
/**
 * How many times in a row nobody answers before the page says the app has stopped. A browser drops every call,
 * those to its own computer too, when a network comes or goes, and an app at full load can miss one.
 */
const UNANSWERED = 4;

let state: Connection = CONNECTION.up;
let asking: ReturnType<typeof setTimeout> | undefined;
const listeners = new Listeners();

const become = (next: Connection): void => {
  if (state === next) return;
  state = next;
  listeners.tell();
};

const ask = async (): Promise<Connection> => {
  try {
    const answer = await fetch(SETTINGS_PATHS.settings, { headers: sessionHeaders() });
    return answer.status === HTTP_STATUS.unauthorized ? CONNECTION.signedOut : CONNECTION.up;
  } catch {
    // No answer is the answer here.
    return CONNECTION.down;
  }
};

/** Asks the app whether it is there, now and until it answers this browser again. It has stopped only once nobody answered several times in a row; a slow answer is waited for. */
export const checkConnection = (): void => {
  if (asking !== undefined) return;
  let unanswered = 0;
  const turn = (): void => {
    void ask().then((found) => {
      unanswered = found === CONNECTION.down ? unanswered + 1 : 0;
      const isUnsure = found === CONNECTION.down && state === CONNECTION.up && unanswered < UNANSWERED;
      if (!isUnsure) become(found);
      const wait = isUnsure ? ASK_SOON_MS : ASK_AGAIN_MS;
      asking = found === CONNECTION.up ? undefined : setTimeout(turn, wait);
    });
  };
  asking = setTimeout(turn, 0);
};

// Another tab opened the app's new link: this one is signed in with it.
onSignedIn(checkConnection);

export const useConnection = (): Connection => useSyncExternalStore(listeners.subscribe, () => state);
