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
  /** `EventSource.CLOSED` once the browser has given up reconnecting. */
  readonly readyState: number;
}

/** `EventSource.CLOSED`: the stream failed in a way the browser will not retry, such as a refused sign-in. */
const SOURCE_CLOSED = 2;

/** How long a tab whose stream failed waits before asking to keep it again, so a tab whose stream works takes over. */
const LOST_RETRY_MS = 5000;

/** Keeps the stream in one tab: `pass` hears what every other tab should hear too, and `onLost` hears when it fails for good. */
type Keep = (pass: (passed: Passed) => void, onLost: () => void) => () => void;

/**
 * The task a tab runs while it holds the stream's lock: keep the stream and pass what it hears to
 * the other tabs. The lock goes back when `onHeld`'s function is called, or by itself when the
 * stream fails for good, after which `onLost` runs.
 */
const holdStream = (keep: Keep, channel: BroadcastChannel, onHeld: (handBack: () => void) => void, onLost: () => void) => (): Promise<void> =>
  new Promise<void>((resolve) => {
    let close = (): void => undefined;
    const handBack = (): void => {
      close();
      resolve();
    };
    close = keep((passed) => { channel.postMessage(passed); }, () => {
      handBack();
      onLost();
    });
    onHeld(handBack);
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
  const keep: Keep = (pass, onLost) => {
    const source = open();
    source.addEventListener("error", () => {
      if (source.readyState === SOURCE_CLOSED) onLost();
    });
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
    if (!share) return keep(() => undefined, () => undefined);
    const channel = new BroadcastChannel(STREAM_SHARING.channel);
    channel.addEventListener("message", (message: MessageEvent<Passed>) => {
      if (message.data.kind === "open") onOpen();
      else deliver(message.data.data);
    });
    const quit = new AbortController();
    let release: (() => void) | null = null;
    let retry: ReturnType<typeof setTimeout> | undefined;
    const ask = (): void => {
      const held = (handBack: () => void): void => { release = handBack; };
      const lost = (): void => {
        release = null;
        retry = setTimeout(ask, LOST_RETRY_MS);
      };
      navigator.locks
        .request(STREAM_SHARING.lock, { signal: quit.signal }, holdStream(keep, channel, held, lost))
        .catch((error: unknown) => {
          // Leaving before this tab's turn to keep the stream withdraws the request; anything else is a failure.
          if (!(error instanceof DOMException && error.name === "AbortError")) reportError(error, "live stream");
        });
    };
    ask();
    return () => {
      quit.abort();
      clearTimeout(retry);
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
