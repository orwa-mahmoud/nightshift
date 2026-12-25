import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import type { KeptEvent } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { useAppEvents, useAppStreamOpened } from "@shared/api/use-app-events";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useState } from "react";
import { type ReadSession, useSessionDetail } from "@shared/chat/api";

type ChatMessage = Extract<AppEvent, { type: typeof EVENT_TYPES.chat }>;

/** A live event, and when this screen heard it, on the clock an answer's `askedAt` is on. */
interface Heard {
  readonly message: ChatMessage;
  readonly at: number;
}

/** Where a conversation stands on this screen: what was kept, and the turn still arriving. */
interface Live {
  readonly sessionId: string | null;
  /** The server's answer this was last brought up to, so a newer one replaces it and the same one does not. */
  readonly loadedAt: number;
  readonly events: readonly KeptEvent[];
  readonly lastSeq: number;
  /** When the last live event added was heard. */
  readonly heardAt: number;
  /** The live events after one that was missed, which wait for the server's answer to fill the gap. */
  readonly ahead: readonly Heard[];
  readonly partial: string;
  readonly thinking: string;
}

const EMPTY: Live = { sessionId: null, loadedAt: 0, events: [], lastSeq: 0, heardAt: 0, ahead: [], partial: "", thinking: "" };

const fromDetail = (sessionId: string, loadedAt: number, detail: ReadSession): Live => ({
  sessionId,
  loadedAt,
  events: detail.events,
  lastSeq: detail.lastSeq,
  heardAt: 0,
  ahead: [],
  partial: detail.partial,
  thinking: detail.thinking,
});

/** The conversation after one more event, which waits when one before it was missed. */
const after = (live: Live, heard: Heard): Live => {
  const { seq, event, turn, at } = heard.message;
  if (seq === null || turn === null) return live;
  // Seen already, here or in the server's answer.
  if (seq <= live.lastSeq) return live;
  if (seq !== live.lastSeq + 1) return { ...live, ahead: [...live.ahead, heard] };
  const next = { ...live, lastSeq: seq, heardAt: heard.at };
  if (event.kind === "text-delta") return { ...next, partial: live.partial + event.text };
  if (event.kind === "thinking-delta") return { ...next, thinking: live.thinking + event.text };
  const kept = [...live.events, { seq, turn, at, event }];
  if (event.kind === "thinking") return { ...next, events: kept, thinking: "" };
  if (event.kind === "message" || event.kind === "turn-end" || event.kind === "interrupted") return { ...next, events: kept, partial: "", thinking: "" };
  return { ...next, events: kept };
};

/**
 * Whether the server's answer is not behind the screen. One asked for after the last event was heard
 * never is, whatever its number: an app that stopped in the middle of a reply counts on from the last
 * event it kept, which is lower than the pieces the screen saw.
 */
const isCurrent = (loaded: ReadSession, live: Live): boolean => loaded.lastSeq >= live.lastSeq || loaded.askedAt > live.heardAt;

/**
 * What the screen holds once the server's latest answer is weighed: that answer when it is for
 * another session or newer than the screen and not behind it, with the waiting events it was asked for too early to hold;
 * the screen's own state for the same session; or nothing for a session not loaded yet.
 */
const settled = (live: Live, sessionId: string | null, loaded: ReadSession | undefined, loadedAt: number): Live => {
  const isSame = live.sessionId === sessionId;
  if (sessionId !== null && loaded !== undefined && (!isSame || (loadedAt > live.loadedAt && isCurrent(loaded, live)))) {
    const waited = isSame ? live.ahead.filter(({ at }) => at >= loaded.askedAt) : [];
    return waited.reduce((live, heard) => after(live, heard), fromDetail(sessionId, loadedAt, loaded));
  }
  return isSame ? live : EMPTY;
};

/**
 * One session as it is now. The server's answer holds every event kept so far and the number of
 * the last one published; each live event carries its own number, so one that follows on is
 * added, one already seen is dropped, and a gap, or the stream opening again after a break, asks
 * the server again, once however many events arrive meanwhile. Nothing is shown twice and nothing is skipped.
 */
export const useLiveSession = (sessionId: string | null) => {
  const detail = useSessionDetail(sessionId);
  const queryClient = useQueryClient();
  const [live, setLive] = useState<Live>(EMPTY);
  // The server's newer answer replaces what the screen holds, unless the screen is already past it.
  const current = settled(live, sessionId, detail.data, detail.dataUpdatedAt);
  if (current !== live) setLive(current);

  const reload = useCallback(() => {
    if (sessionId !== null) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
  }, [sessionId, queryClient]);

  const onEvent = useCallback(
    (message: AppEvent) => {
      if (message.type !== EVENT_TYPES.chat || message.sessionId !== sessionId) return;
      // Where the conversation stands, or its line of waiting messages, changed, here or in another window.
      if (message.event.kind === "state" || message.event.kind === "line") {
        reload();
        return;
      }
      // An ask opens or closes what the agent waits on, which the server's answer lists.
      if (message.event.kind === "permission-request" || message.event.kind === "question" || message.event.kind === "ask-closed") reload();
      const heard = { message, at: performance.now() };
      setLive((before) => (before.sessionId === sessionId ? after(before, heard) : before));
    },
    [sessionId, reload],
  );
  useAppEvents(onEvent);
  useAppStreamOpened(reload);
  const isMissing = current.ahead.length > 0;
  useEffect(() => { if (isMissing) reload(); }, [isMissing, current.loadedAt, reload]);
  return { detail, events: current.events, partial: current.partial, thinking: current.thinking };
};
