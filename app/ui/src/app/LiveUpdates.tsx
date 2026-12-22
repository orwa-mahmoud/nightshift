import type { AppEvent } from "@contracts/events";
import { EVENT_TYPES } from "@contracts/events";
import { QUERY_KEYS } from "@core/constants";
import { CONNECTION, useConnection } from "@shared/api/connection";
import { useAppEvents, useAppStreamOpened } from "@shared/api/use-app-events";
import { refreshCharacters } from "@shared/characters/api";
import { refreshRecords } from "@shared/projects/records";
import { refreshSkills } from "@shared/skills/api";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";

/** What a change of the list touches: the list, which folders are on it, and which project a conversation is in. */
const LISTED = [QUERY_KEYS.projects, QUERY_KEYS.everyFolder, QUERY_KEYS.chatSessions];

/** The events of a conversation after which its agent waits for the person, or no longer does. */
const ASKING: ReadonlySet<string> = new Set(["permission-request", "question", "ask-closed", "state"]);

/**
 * A live event marks what it changed as stale; the screens refetch what they show. After a break, in the
 * stream or in the app itself, everything is read again: what changed meanwhile was not heard.
 */
export const LiveUpdates = () => {
  const queryClient = useQueryClient();
  const onEvent = useCallback(
    (event: AppEvent) => {
      if (event.type === EVENT_TYPES.projectsChanged) for (const queryKey of LISTED) void queryClient.invalidateQueries({ queryKey });
      // A shift writes its records often: refresh what reads them, never the agents or the settings.
      if (event.type === EVENT_TYPES.recordsChanged) refreshRecords(queryClient);
      if (event.type === EVENT_TYPES.catalogAsks || (event.type === EVENT_TYPES.chat && ASKING.has(event.event.kind))) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.asks });
      if (event.type === EVENT_TYPES.chatDeleted) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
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
