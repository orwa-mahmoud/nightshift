import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { QUERY_KEYS } from "@core/constants";
import { CONNECTION, useConnection } from "@shared/api/connection";
import { useAppEvents, useAppStreamOpened } from "@shared/api/use-app-events";
import { refreshCharacters } from "@shared/characters/api";
import { followRecords, refreshProjects } from "@shared/projects/records";
import { refreshSkills } from "@shared/skills/api";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useRef } from "react";

/** The events of a conversation after which its agent waits for the person, or no longer does. */
const ASKING: ReadonlySet<string> = new Set(["permission-request", "question", "ask-closed", "state"]);

/**
 * A live event marks what it changed as stale; the screens refetch what they show. After a break, in the
 * stream or in the app itself, everything is read again: what changed meanwhile was not heard.
 */
export const LiveUpdates = () => {
  const queryClient = useQueryClient();
  const recordsChanged = useMemo(() => followRecords(queryClient), [queryClient]);
  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type === EVENT_TYPES.projectsChanged) refreshProjects(queryClient);
      // A shift writes its records often: refresh what reads them, never the agents or the settings.
      if (event.type === EVENT_TYPES.recordsChanged) recordsChanged(event.projectId, event.progress);
      if (event.type === EVENT_TYPES.catalogAsks || (event.type === EVENT_TYPES.chat && ASKING.has(event.event.kind))) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.asks });
      if (event.type === EVENT_TYPES.chatDeleted) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
      // Where any conversation stands shows in the list, whichever one is open; the open one reads itself again.
      if (event.type === EVENT_TYPES.chat && event.event.kind === "state") void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions, exact: true });
      if (event.type === EVENT_TYPES.councilChanged) {
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.councils(event.projectId) });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.council(event.councilId) });
      }
      if (event.type === EVENT_TYPES.boardChanged) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.board(event.projectId, event.planKey) });
      if (event.type === EVENT_TYPES.schedulesChanged) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.schedules });
      if (event.type === EVENT_TYPES.charactersChanged) {
        refreshCharacters(queryClient);
        void refreshSkills(queryClient);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.everyPlan });
      }
    },
    [queryClient, recordsChanged],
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
