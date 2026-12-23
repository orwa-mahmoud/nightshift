import { API_PATHS } from "@contracts/api";
import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { useEffect } from "react";
import { checkConnection } from "./connection";
import { withPass } from "./session";

type Listener = (event: AppEvent) => void;

/** The channel the tabs of the app talk over about the stream one of them keeps. */
export const STREAM_CHANNEL = "nightshift-events";

/**
 * What one tab tells the others: what it heard on the stream it keeps, that the stream broke, that it
 * keeps one, or that it stopped; and the question whether any tab does.
 */
type Passed =
  | { readonly kind: "event"; readonly data: string }
  | { readonly kind: "open" }
  | { readonly kind: "broke" }
  | { readonly kind: "here"; readonly from: string }
  | { readonly kind: "bye" }
  | { readonly kind: "who" };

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

/** How long a tab waits for an answer before it keeps the stream itself, and how often it asks again. */
const ROLL_CALL = { answerMs: 300, everyMs: 10_000 } as const;
export type RollCall = Readonly<Record<keyof typeof ROLL_CALL, number>>;

/** Keeps the stream in one tab: `pass` hears what every other tab should hear too, and `onLost` hears when it fails for good. */
type Keep = (pass: (passed: Passed) => void, onLost: () => void) => () => void;

/**
 * Shares one stream between the tabs. A tab asks who keeps it and keeps it itself when nobody answers,
 * so a tab the browser put to sleep, which answers nothing, never leaves the others without one. When
 * two keep it at once, the one with the lower name goes on.
 */
const shareStream = (keep: Keep, rollCall: RollCall, heard: { readonly attached: () => void; readonly open: () => void; readonly broke: () => void; readonly event: (data: string) => void }): (() => void) => {
  const me = crypto.randomUUID();
  const channel = new BroadcastChannel(STREAM_CHANNEL);
  const say = (passed: Passed): void => { channel.postMessage(passed); };
  let close: (() => void) | null = null;
  let answered = false;
  let notBefore = 0;
  let waiting: ReturnType<typeof setTimeout> | undefined;

  const letGo = (): void => {
    close?.();
    close = null;
  };
  const take = (): void => {
    close = keep(say, () => {
      letGo();
      // Its stream failed for good, so another tab goes first.
      notBefore = Date.now() + LOST_RETRY_MS;
      say({ kind: "bye" });
    });
    say({ kind: "here", from: me });
  };
  const call = (): void => {
    if (close !== null) return;
    answered = false;
    say({ kind: "who" });
    clearTimeout(waiting);
    waiting = setTimeout(() => {
      if (!answered && close === null && Date.now() >= notBefore) take();
    }, rollCall.answerMs);
  };
  const onHere = (from: string): void => {
    answered = true;
    heard.attached();
    if (close === null) return;
    if (from < me) letGo();
    else say({ kind: "here", from: me });
  };
  channel.addEventListener("message", ({ data }: MessageEvent<Passed>) => {
    if (data.kind === "who") {
      if (close !== null) say({ kind: "here", from: me });
    } else if (data.kind === "here") onHere(data.from);
    else if (data.kind === "bye") call();
    // A tab that keeps a stream hears everything on its own.
    else if (close === null) {
      if (data.kind === "open") heard.open();
      else if (data.kind === "broke") heard.broke();
      else heard.event(data.data);
    }
  });
  const onSeen = (): void => { if (document.visibilityState === "visible") call(); };
  document.addEventListener("visibilitychange", onSeen);
  const again = setInterval(call, rollCall.everyMs);
  call();
  return () => {
    document.removeEventListener("visibilitychange", onSeen);
    clearInterval(again);
    clearTimeout(waiting);
    if (close !== null) {
      letGo();
      say({ kind: "bye" });
    }
    channel.close();
  };
};

const openSource = (): EventSource => new EventSource(withPass(API_PATHS.events));

/** Whether this browser can share one stream between its tabs. */
const canShare = (): boolean => typeof BroadcastChannel !== "undefined";

/**
 * One live stream for every tab of the app. A browser keeps only six connections open to one
 * server, and a stream holds one for as long as it lives, so a stream per tab would leave six open
 * tabs with no connection for anything else. One tab keeps the stream and passes each event to the
 * other tabs; when it closes or falls silent, another tab keeps one.
 */
export const createStream = (open: () => StreamSource = openSource, share: boolean = canShare(), rollCall: RollCall = ROLL_CALL, onBroke: () => void = checkConnection) => {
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
      onBroke();
      pass({ kind: "broke" });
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

  const start = (): (() => void) =>
    share ? shareStream(keep, rollCall, { attached: () => { opened = true; }, open: onOpen, broke: onBroke, event: deliver }) : keep(() => undefined, () => undefined);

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
