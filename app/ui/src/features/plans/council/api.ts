import type {
  CouncilDecisionRequest,
  CouncilDetail,
  CouncilList,
  CouncilMessageRequest,
  CouncilSettingsChange,
  ParticipantChange,
  ParticipantRequest,
  StartCouncilRequest,
} from "@contracts/council";
import { COUNCIL_PATHS } from "@contracts/council";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { type QueryClient, useQuery } from "@tanstack/react-query";

/** A project's councils, every plan's, and the settings a new one starts with. */
export const useCouncils = (projectId: string) =>
  useQuery({
    queryKey: QUERY_KEYS.councils(projectId),
    queryFn: ({ signal }) => getJson<CouncilList>(`${COUNCIL_PATHS.councils}?${new URLSearchParams({ projectId }).toString()}`, signal),
  });

/** One council as it stands: its settings, participants, everything said, the plan's revision and the capacity now. */
export const useCouncil = (councilId: string) =>
  useQuery({ queryKey: QUERY_KEYS.council(councilId), queryFn: ({ signal }) => getJson<CouncilDetail>(COUNCIL_PATHS.council(councilId), signal) });

export const startCouncil = (request: StartCouncilRequest) => sendJson<CouncilDetail>(COUNCIL_PATHS.councils, "POST", request);

export const changeSettings = (councilId: string, change: CouncilSettingsChange) => sendJson<undefined>(COUNCIL_PATHS.council(councilId), "PATCH", change);

export const addParticipant = (councilId: string, request: ParticipantRequest) => sendJson<{ participant: string }>(COUNCIL_PATHS.participants(councilId), "POST", request);

export const removeParticipant = (councilId: string, participantId: string) => sendJson<undefined>(COUNCIL_PATHS.participant(councilId, participantId), "DELETE");

export const changeParticipant = (councilId: string, participantId: string, change: ParticipantChange) =>
  sendJson<undefined>(COUNCIL_PATHS.participant(councilId, participantId), "PATCH", change);

export const sendMessage = (councilId: string, request: CouncilMessageRequest) => sendJson<{ question: number }>(COUNCIL_PATHS.messages(councilId), "POST", request);

/** Deletes a council with its participants' conversations. */
export const deleteCouncil = (councilId: string) => sendJson<undefined>(COUNCIL_PATHS.council(councilId), "DELETE");

export const stopCouncil = (councilId: string) => sendJson<undefined>(COUNCIL_PATHS.stop(councilId), "POST");

export const decide = (councilId: string, request: CouncilDecisionRequest) => sendJson<undefined>(COUNCIL_PATHS.decisions(councilId), "POST", request);

/** After a change: the council and the project's list are read again. The live stream does the same for changes made elsewhere. */
export const refreshCouncil = async (queryClient: QueryClient, projectId: string, councilId: string): Promise<void> => {
  void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.councils(projectId) });
  await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.council(councilId) });
};
