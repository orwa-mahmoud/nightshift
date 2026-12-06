import { API_PATHS } from "@contracts/api";
import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { useEffect } from "react";

/** Listens to the server's live stream while the screen is open; the browser reconnects on its own. */
export const useAppEvents = (onEvent: (event: AppEvent) => void): void => {
  useEffect(() => {
    const source = new EventSource(API_PATHS.events, { withCredentials: true });
    const handle = (message: MessageEvent<string>): void => {
      onEvent(JSON.parse(message.data) as AppEvent);
    };
    const types = Object.values(EVENT_TYPES);
    for (const type of types) source.addEventListener(type, handle);
    return () => {
      for (const type of types) source.removeEventListener(type, handle);
      source.close();
    };
  }, [onEvent]);
};
