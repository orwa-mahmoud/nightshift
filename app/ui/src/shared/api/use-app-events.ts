import { API_PATHS } from "@contracts/api";
import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { useEffect } from "react";

type Listener = (event: AppEvent) => void;

/**
 * One live stream for the whole screen, shared by every listener: a browser allows only a few open
 * connections to one server, and each extra stream would hold one of them.
 */
const stream = (() => {
  const listeners = new Set<Listener>();
  let source: EventSource | null = null;
  const handle = (message: MessageEvent<string>): void => {
    const event = JSON.parse(message.data) as AppEvent;
    for (const listener of [...listeners]) listener(event);
  };
  return {
    subscribe(listener: Listener): () => void {
      listeners.add(listener);
      if (source === null) {
        source = new EventSource(API_PATHS.events, { withCredentials: true });
        for (const type of Object.values(EVENT_TYPES)) source.addEventListener(type, handle);
      }
      return () => {
        listeners.delete(listener);
        if (listeners.size > 0 || source === null) return;
        for (const type of Object.values(EVENT_TYPES)) source.removeEventListener(type, handle);
        source.close();
        source = null;
      };
    },
  };
})();

/** Listens to the server's live stream while the screen is open; the browser reconnects on its own. */
export const useAppEvents = (onEvent: Listener): void => {
  useEffect(() => stream.subscribe(onEvent), [onEvent]);
};
