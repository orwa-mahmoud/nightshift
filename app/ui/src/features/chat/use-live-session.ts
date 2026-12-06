import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { SESSION_STATES } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { useAppEvents } from "@shared/api/use-app-events";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { useSessionDetail } from "@shared/chat/api";

/**
 * One session as it is now: its transcript and waiting asks from the server, plus the reply the
 * agent is still writing. Every finished event reloads the transcript, which stays the one truth.
 */
export const useLiveSession = (sessionId: string | null) => {
  const detail = useSessionDetail(sessionId);
  const queryClient = useQueryClient();
  const [streaming, setStreaming] = useState("");
  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type !== EVENT_TYPES.chat || event.sessionId !== sessionId) return;
      const update = event.event;
      if (update.kind === "text-delta") {
        setStreaming((text) => text + update.text);
        return;
      }
      if (update.kind === "message" || update.kind === "turn-end" || (update.kind === "state" && update.state !== SESSION_STATES.working)) setStreaming("");
      void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId ?? "") });
      if (update.kind === "state") void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
    },
    [sessionId, queryClient],
  );
  useAppEvents(onEvent);
  return { detail, streaming };
};
