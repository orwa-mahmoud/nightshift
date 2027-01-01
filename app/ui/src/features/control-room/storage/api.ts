import { AGENT_SESSION_PATHS, type AgentSessionsResponse, type NightshiftRoomResponse, type ShowSessionRequest, type TakenOutSessions, type TakeOutSessionsRequest } from "@contracts/agent-sessions";
import { STORAGE_STATES } from "@contracts/health";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { MEASURING_EVERY_MS } from "@shared/projects/use-project-storage";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { without } from "./sessions";

/** Every session of every agent. A look measures only what changed since the one before. */
export const useAgentSessions = () =>
  useQuery({ queryKey: QUERY_KEYS.agentSessions, queryFn: ({ signal }) => getJson<AgentSessionsResponse>(AGENT_SESSION_PATHS.all, signal) });

/** Shows a session in the system's file manager. */
export const showSession = (session: ShowSessionRequest) => sendJson<null>(AGENT_SESSION_PATHS.show, "POST", session);

/** Moves sessions to the system's Trash. What went leaves the list and the sums at once; then everything is looked at again. */
export const useTakeOut = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (request: TakeOutSessionsRequest) => sendJson<TakenOutSessions>(AGENT_SESSION_PATHS.trash, "POST", request),
    onMutate: () => queryClient.cancelQueries({ queryKey: QUERY_KEYS.agentSessions }),
    onSuccess: ({ moved }) => { queryClient.setQueryData<AgentSessionsResponse>(QUERY_KEYS.agentSessions, (look) => (look === undefined ? undefined : without(look, moved))); },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.agentSessions });
      void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.alerts });
    },
  });
};

const isMeasuring = (room: NightshiftRoomResponse | undefined): boolean =>
  room?.projects.some(({ storage }) => storage.state === STORAGE_STATES.unmeasured) === true;

/** The room Nightshift's own work takes in each project, as it was last measured; one never measured is asked for again until it is. */
export const useNightshiftRoom = () =>
  useQuery({
    queryKey: QUERY_KEYS.nightshiftRoom,
    queryFn: ({ signal }) => getJson<NightshiftRoomResponse>(AGENT_SESSION_PATHS.nightshift, signal),
    refetchInterval: ({ state }) => (isMeasuring(state.data) ? MEASURING_EVERY_MS : false),
  });

/** Measures again what is out of date of Nightshift's own work. */
export const useMeasureNightshift = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => sendJson<NightshiftRoomResponse>(AGENT_SESSION_PATHS.nightshift, "POST", {}),
    onSuccess: (room) => { queryClient.setQueryData(QUERY_KEYS.nightshiftRoom, room); },
  });
};
