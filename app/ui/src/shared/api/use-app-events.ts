import { API_PATHS } from "@contracts/api";
import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { useEffect } from "react";
import { reportError } from "./report-error";

type Listener = (event: AppEvent) => void;

/** The lock one tab holds while it keeps the stream, and the channel it passes the stream on over. */
export const STREAM_SHARING = { lock: "nightshift-events", channel: "nightshift-events" } as const;

/** What the tab that keeps the stream passes on to the others. */
type Passed = { readonly kind: "event"; readonly data: string } | { readonly kind: "open" };

/** The source of the live stream; a seam for tests. */
export interface StreamSource {
  readonly addEventListener: (type: string, listener: (message: MessageEvent<string>) => void) => void;
  readonly close: () => void;
}

/**
 * The task a tab runs while it holds the stream's lock: keep the stream, pass what it hears to the
 * other tabs, and hand the lock back once `onRelease`'s function is called.
 */
const holdStream = (keep: (pass: (passed: Passed) => void) => () => void, channel: BroadcastChannel, onRelease: (release: () => void) => void) => (): Promise<void> =>
  new Promise<void>((resolve) => {
    const close = keep((passed) => { channel.postMessage(passed); });
    onRelease(() => {
      close();
      resolve();
    });
  });

const openSource = (): EventSource => new EventSource(API_PATHS.events, { withCredentials: true });

/** Whether this browser can share one stream between its tabs. */
const canShare = (): boolean => typeof BroadcastChannel !== "undefined" && typeof navigator !== "undefined" && "locks" in navigator;

/**
 * One live stream for every tab of the app. A browser keeps only six connections open to one
 * server, and a stream holds one for as long as it lives, so a stream per tab would leave six open
 * tabs with no connection for anything else. One tab holds a lock and keeps the stream; it passes
 * each event to the other tabs, and when it closes, another tab takes the lock and the stream.
 */
export const createStream = (open: () => StreamSource = openSource, share: boolean = canShare()) => {
  const listeners = new Set<Listener>();
  const openers = new Set<() => void>();
  let opened = false;
  let stop: (() => void) | null = null;

  /** The stream opened: the first time is the start, every later time follows a break. */
  const onOpen = (): void => {
    if (opened) for (const opener of openers) opener();
    opened = true;
  };
  const deliver = (data: string): void => {
    const event = JSON.parse(data) as AppEvent;
    for (const listener of listeners) listener(event);
  };

  /** Keeps the stream in this tab, calling `pass` with what every other tab should hear too. */
  const keep = (pass: (passed: Passed) => void): (() => void) => {
    const source = open();
    source.addEventListener("open", () => {
      onOpen();
      pass({ kind: "open" });
    });
    for (const type of Object.values(EVENT_TYPES)) {
      source.addEventListener(type, (message) => {
        deliver(message.data);
        pass({ kind: "event", data: message.data });
      });
    }
    return () => { source.close(); };
  };

  const start = (): (() => void) => {
    if (!share) return keep(() => undefined);
    const channel = new BroadcastChannel(STREAM_SHARING.channel);
    channel.addEventListener("message", (message: MessageEvent<Passed>) => {
      if (message.data.kind === "open") onOpen();
      else deliver(message.data.data);
    });
    const quit = new AbortController();
    let release: (() => void) | null = null;
    navigator.locks
      .request(STREAM_SHARING.lock, { signal: quit.signal }, holdStream(keep, channel, (handBack) => { release = handBack; }))
      .catch((error: unknown) => {
        // Leaving before this tab's turn to keep the stream withdraws the request; anything else is a failure.
        if (!(error instanceof DOMException && error.name === "AbortError")) reportError(error, "live stream");
      });
    return () => {
      quit.abort();
      release?.();
      channel.close();
    };
  };

  return {
    subscribe(listener: Listener): () => void {
      listeners.add(listener);
      if (stop === null) {
        opened = false;
        stop = start();
      }
      return () => {
        listeners.delete(listener);
        if (listeners.size > 0 || stop === null) return;
        stop();
        stop = null;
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
};

const stream = createStream();

/** Listens to the server's live stream while the screen is open; the browser reconnects on its own. */
export const useAppEvents = (onEvent: Listener): void => {
  useEffect(() => stream.subscribe(onEvent), [onEvent]);
};

/** Runs `onOpened` each time the live stream opens again after a break: whatever was sent meanwhile was missed. */
export const useAppStreamOpened = (onOpened: () => void): void => {
  useEffect(() => stream.reopened(onOpened), [onOpened]);
};
