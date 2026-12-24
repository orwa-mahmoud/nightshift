import type { SessionPurpose, StartSessionRequest } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef, useState } from "react";
import { useShown } from "@shared/hooks/use-shown";
import { startSession } from "@shared/chat/api";

/** What a conversation is started on. */
export type StartOn = Omit<StartSessionRequest, "purpose">;

interface StartedSession {
  /** The conversation started here before its first message or attachment, until the place that shows it opens it by its id. */
  readonly startedId: string | null;
  /** The conversation open, or one started now with `startOn`: once, whether a message or an attachment comes first. */
  readonly openOrStart: (startOn: () => Promise<StartOn>) => Promise<string>;
}

/** Starts a conversation of `purpose` on first use, when `sessionId` says none is open. */
export const useStartedSession = (sessionId: string | null, purpose: SessionPurpose, onStarted: ((sessionId: string) => void) | undefined): StartedSession => {
  const queryClient = useQueryClient();
  const isShown = useShown();
  const [startedId, setStartedId] = useState<string | null>(null);
  const starting = useRef<Promise<string> | null>(null);
  const openOrStart = useCallback((startOn: () => Promise<StartOn>): Promise<string> => {
    if (sessionId !== null) return Promise.resolve(sessionId);
    const begin = async (): Promise<string> => {
      try {
        const started = await startSession({ ...(await startOn()), purpose });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        setStartedId(started.id);
        if (isShown()) onStarted?.(started.id);
        return started.id;
      } catch (cause) {
        // A start that failed is tried again by the next message or attachment.
        starting.current = null;
        throw cause;
      }
    };
    starting.current ??= begin();
    return starting.current;
  }, [sessionId, purpose, queryClient, isShown, onStarted]);
  return { startedId, openOrStart };
};
