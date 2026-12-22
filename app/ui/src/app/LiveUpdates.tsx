import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { NOT_RECORD_KEYS, QUERY_KEYS } from "@core/constants";
import { useAppEvents, useAppStreamOpened } from "@shared/api/use-app-events";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

/** The events of a conversation after which its agent waits for the person, or no longer does. */
const ASKING: ReadonlySet<string> = new Set(["permission-request", "question", "ask-closed", "state"]);

/** A live event marks what it changed as stale; the screens refetch what they show. */
export const LiveUpdates = () => {
  const queryClient = useQueryClient();
  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type === EVENT_TYPES.projectsChanged) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projects });
      // A shift writes its records often: refresh what reads them, never the agents or the settings.
      if (event.type === EVENT_TYPES.recordsChanged) void queryClient.invalidateQueries({ predicate: (query) => !NOT_RECORD_KEYS.has(String(query.queryKey[0])) });
      if (event.type === EVENT_TYPES.catalogAsks || (event.type === EVENT_TYPES.chat && ASKING.has(event.event.kind))) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.asks });
      if (event.type === EVENT_TYPES.chatDeleted) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
      if (event.type === EVENT_TYPES.councilChanged) {
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.councils(event.projectId) });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.council(event.councilId) });
      }
      if (event.type === EVENT_TYPES.boardChanged) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.board(event.projectId, event.planKey) });
      if (event.type === EVENT_TYPES.schedulesChanged) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.schedules });
    },
    [queryClient],
  );
  useAppEvents(onEvent);
  // What was asked or answered while the stream was away was missed.
  useAppStreamOpened(useCallback(() => { void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.asks }); }, [queryClient]));
  return null;
};
