import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { NOT_RECORD_KEYS, QUERY_KEYS } from "@core/constants";
import { CONNECTION, useConnection } from "@shared/api/connection";
import { useAppEvents, useAppStreamOpened } from "@shared/api/use-app-events";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";

/**
 * A live event marks what it changed as stale; the screens refetch what they show. After a break, in the
 * stream or in the app itself, everything is read again: what changed meanwhile was not heard.
 */
export const LiveUpdates = () => {
  const queryClient = useQueryClient();
  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type === EVENT_TYPES.projectsChanged) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.projects });
      // A shift writes its records often: refresh what reads them, never the agents or the settings.
      if (event.type === EVENT_TYPES.recordsChanged) void queryClient.invalidateQueries({ predicate: (query) => !NOT_RECORD_KEYS.has(String(query.queryKey[0])) });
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
  const readAgain = useCallback(() => { void queryClient.invalidateQueries(); }, [queryClient]);
  useAppStreamOpened(readAgain);
  const connection = useConnection();
  const before = useRef(connection);
  useEffect(() => {
    if (connection === CONNECTION.up && before.current !== CONNECTION.up) readAgain();
    before.current = connection;
  }, [connection, readAgain]);
  return null;
};
