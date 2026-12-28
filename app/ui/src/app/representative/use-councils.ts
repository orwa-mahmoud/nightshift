import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { type CouncilDetail, COUNCIL_PATHS } from "@contracts/council";
import { QUERY_KEYS } from "@core/constants";
import { addParticipant, startCouncil } from "@features/plans/council/api";
import { participantArgument, participantsArgument, seatedAs } from "@features/plans/council/requests";
import { noted, useSeatAsked } from "@shared/agents/use-seat-asked";
import { getJson } from "@shared/api/client";
import { requiredTextArgument, objectSchema } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { useQueryClient } from "@tanstack/react-query";
import { useLocation } from "react-router";
import { PROJECT, useDispatchAllowed } from "./place";

const PARTICIPANT_FIELDS = {
  host: { type: "string", description: "The agent, as the agents discovery names it." },
  model: { type: "string", description: "Its model; left out, its default." },
  label: { type: "string", description: "What the person calls it." },
  character: { type: "string", description: "The character it acts as, by id." },
} as const;

/** The councils a representative convenes and joins. */
export const useCouncils = (): void => {
  const { pathname } = useLocation();
  const allowed = useDispatchAllowed();
  const queryClient = useQueryClient();
  const chatSeat = useSeatAsked("chat");

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.convene,
        kind: ACTION_KINDS.write,
        description: "Convene a planning council on one waiting plan of a project, with the participants named.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: PROJECT,
            planKey: { type: "string", description: "The waiting plan, by key." },
            participants: { type: "array", items: { type: "object", properties: PARTICIPANT_FIELDS, required: ["host"], additionalProperties: false } },
          },
          required: ["projectId", "planKey", "participants"],
          additionalProperties: false,
        },
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: async (args) => {
        const seats = participantsArgument(args.participants).map((each) => seatedAs(each, chatSeat));
        const result = await startCouncil({ projectId: requiredTextArgument(args, "projectId"), planKey: requiredTextArgument(args, "planKey"), participants: seats.map((seat) => seat.participant) });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.everyCouncilList });
        return { councilId: result.council.id, ...noted(seats.map((seat) => seat.note)) };
      },
    }),
    [pathname, chatSeat],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.join,
        kind: ACTION_KINDS.write,
        description: "Join a project's council as one more participant.",
        arguments: objectSchema(
          { projectId: PROJECT, councilId: { type: "string", description: "The council, by id." }, ...PARTICIPANT_FIELDS },
          ["projectId", "councilId", "host"],
        ),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: async (args) => {
        const councilId = requiredTextArgument(args, "councilId");
        const projectId = requiredTextArgument(args, "projectId");
        const detail = await getJson<CouncilDetail>(COUNCIL_PATHS.council(councilId));
        if (detail.council.projectId !== projectId) throw new Error(`the council ${councilId} belongs to ${detail.council.projectId}, not ${projectId}`);
        const { participant, note } = seatedAs(participantArgument(args, "the participant"), chatSeat);
        const result = await addParticipant(councilId, participant);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.council(councilId) });
        return { ...result, ...noted([note]) };
      },
    }),
    [pathname, chatSeat],
  );
};
