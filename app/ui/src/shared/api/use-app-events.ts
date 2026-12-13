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
  const openers = new Set<() => void>();
  let source: EventSource | null = null;
  let opened = false;
  /** The stream opened: the first time is the start, every later time follows a break. */
  const onOpen = (): void => {
    if (opened) for (const opener of openers) opener();
    opened = true;
  };
  const handle = (message: MessageEvent<string>): void => {
    const event = JSON.parse(message.data) as AppEvent;
    for (const listener of listeners) listener(event);
  };
  return {
    subscribe(listener: Listener): () => void {
      listeners.add(listener);
      if (source === null) {
        source = new EventSource(API_PATHS.events, { withCredentials: true });
        opened = false;
        source.addEventListener("open", onOpen);
        for (const type of Object.values(EVENT_TYPES)) source.addEventListener(type, handle);
      }
      return () => {
        listeners.delete(listener);
        if (listeners.size > 0 || source === null) return;
        for (const type of Object.values(EVENT_TYPES)) source.removeEventListener(type, handle);
        source.removeEventListener("open", onOpen);
        source.close();
        source = null;
      };
    },
    /** Hear when the stream opens again after a break, during which events may have been missed. */
    reopened(opener: () => void): () => void {
      openers.add(opener);
      return () => {
        openers.delete(opener);
      };
    },
  };
})();

/** Listens to the server's live stream while the screen is open; the browser reconnects on its own. */
export const useAppEvents = (onEvent: Listener): void => {
  useEffect(() => stream.subscribe(onEvent), [onEvent]);
};

/** Runs `onOpened` each time the live stream opens again after a break: whatever was sent meanwhile was missed. */
export const useAppStreamOpened = (onOpened: () => void): void => {
  useEffect(() => stream.reopened(onOpened), [onOpened]);
};
