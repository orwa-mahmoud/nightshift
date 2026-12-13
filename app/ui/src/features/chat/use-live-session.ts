import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import type { KeptEvent, SessionDetail } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { useAppEvents, useAppStreamOpened } from "@shared/api/use-app-events";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { useSessionDetail } from "@shared/chat/api";

/** Where a conversation stands on this screen: what was kept, and the turn still arriving. */
interface Live {
  readonly sessionId: string | null;
  /** The server's answer this was last brought up to, so a newer one replaces it and the same one does not. */
  readonly loadedAt: number;
  readonly events: readonly KeptEvent[];
  readonly lastSeq: number;
  readonly partial: string;
  readonly thinking: string;
}

const EMPTY: Live = { sessionId: null, loadedAt: 0, events: [], lastSeq: 0, partial: "", thinking: "" };

const fromDetail = (sessionId: string, loadedAt: number, detail: SessionDetail): Live => ({
  sessionId,
  loadedAt,
  events: detail.events,
  lastSeq: detail.lastSeq,
  partial: detail.partial,
  thinking: detail.thinking,
});

/**
 * What the screen holds once the server's latest answer is weighed: that answer when it is for
 * another session or newer than the screen and not behind it, the screen's own state for the same
 * session, or nothing for a session not loaded yet.
 */
const settled = (live: Live, sessionId: string | null, loaded: SessionDetail | undefined, loadedAt: number): Live => {
  if (sessionId !== null && loaded !== undefined && (live.sessionId !== sessionId || (loadedAt > live.loadedAt && loaded.lastSeq >= live.lastSeq))) {
    return fromDetail(sessionId, loadedAt, loaded);
  }
  return live.sessionId === sessionId ? live : EMPTY;
};

type ChatMessage = Extract<AppEvent, { type: typeof EVENT_TYPES.chat }>;

/** The conversation after one more event, or null when the event does not follow on and the server has to be asked again. */
const after = (live: Live, message: ChatMessage): Live | null => {
  const { seq, event, turn, at } = message;
  if (seq === null || turn === null) return live;
  // Seen already, here or in the server's answer.
  if (seq <= live.lastSeq) return live;
  // Something between was missed.
  if (seq !== live.lastSeq + 1) return null;
  const next = { ...live, lastSeq: seq };
  if (event.kind === "text-delta") return { ...next, partial: live.partial + event.text };
  if (event.kind === "thinking-delta") return { ...next, thinking: live.thinking + event.text };
  const kept = [...live.events, { seq, turn, at, event }];
  if (event.kind === "thinking") return { ...next, events: kept, thinking: "" };
  if (event.kind === "message" || event.kind === "turn-end" || event.kind === "interrupted") return { ...next, events: kept, partial: "", thinking: "" };
  return { ...next, events: kept };
};

/**
 * One session as it is now. The server's answer holds every event kept so far and the number of
 * the last one published; each live event carries its own number, so one that follows on is
 * added, one already seen is dropped, and a gap, or the stream opening again after a break, asks
 * the server again. Nothing is shown twice and nothing is skipped.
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
      if (message.event.kind === "state") {
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        reload();
        return;
      }
      // The line of waiting messages changed, here or in another window.
      if (message.event.kind === "line") {
        reload();
        return;
      }
      // An ask opens or closes what the agent waits on, which the server's answer lists.
      if (message.event.kind === "permission-request" || message.event.kind === "question" || message.event.kind === "ask-closed") reload();
      setLive((before) => {
        if (before.sessionId !== sessionId) return before;
        const next = after(before, message);
        if (next === null) {
          reload();
          return before;
        }
        return next;
      });
    },
    [sessionId, queryClient, reload],
  );
  useAppEvents(onEvent);
  useAppStreamOpened(reload);
  return { detail, events: current.events, partial: current.partial, thinking: current.thinking };
};
