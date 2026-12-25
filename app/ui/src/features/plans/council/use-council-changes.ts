import type { CouncilAction, CouncilSettingsChange, ParticipantChange, ParticipantRequest } from "@contracts/council";
import { CHARACTER_SCOPES } from "@contracts/characters";
import { chooseCharacter, refreshCharacters } from "@shared/characters/api";
import { useQueryClient } from "@tanstack/react-query";
import { addParticipant, changeParticipant, changeSettings, decide, refreshCouncil, removeParticipant, sendMessage, stopCouncil } from "./api";
import { messageRequestOf } from "./requests";

/** Every change the council takes, each the same for a click and for the assistant, followed by reading the council again. */
export const useCouncilChanges = (projectId: string, councilId: string) => {
  const queryClient = useQueryClient();
  const after = async <T,>(change: Promise<T>): Promise<T> => {
    const result = await change;
    void refreshCouncil(queryClient, projectId, councilId);
    return result;
  };
  /** A change that is done once the council is read again, for a field that shows it until then. */
  const afterReading = async <T,>(change: Promise<T>): Promise<T> => {
    const result = await change;
    await refreshCouncil(queryClient, projectId, councilId);
    return result;
  };
  return {
    message: (text: string, action: CouncilAction, picked: readonly string[]) => after(sendMessage(councilId, messageRequestOf(text, action, picked))),
    /** A message whose recipients are named as the council takes them, by participant id, label or group. */
    messageTo: (text: string, action: CouncilAction, to: readonly string[] | undefined) => after(sendMessage(councilId, { text, action, ...(to === undefined ? {} : { to }) })),
    join: (request: ParticipantRequest) => after(addParticipant(councilId, request)),
    leave: (participantId: string) => after(removeParticipant(councilId, participantId)),
    participant: (participantId: string, change: ParticipantChange) => afterReading(changeParticipant(councilId, participantId, change)),
    /** A character for one participant alone; null follows the project's or the person's choice again. */
    character: async (participantId: string, character: string | null) => {
      refreshCharacters(queryClient, await after(chooseCharacter({ scope: CHARACTER_SCOPES.participant, target: participantId, council: councilId, character })));
    },
    settings: (change: CouncilSettingsChange) => afterReading(changeSettings(councilId, change)),
    decide: (question: number, text: string) => after(decide(councilId, { question, text })),
    stop: () => after(stopCouncil(councilId)),
  };
};

export type Changes = ReturnType<typeof useCouncilChanges>;
