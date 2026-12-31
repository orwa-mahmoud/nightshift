import { ACTION_KINDS } from "@contracts/catalog";
import type { SeatRole } from "@contracts/plans";
import { SEAT_ROLES } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { seatOfChoice, withEffort } from "@shared/agents/seat-choice";
import { setRoleDefault } from "./api";

/** The seat of a call that takes a default off. */
const NO_SEAT = "";

/** Registers the action that sets who a role of the project falls to when a plan names nobody. */
export const useSetDefaultAction = (projectId: string, seats: readonly string[]): void => {
  const queryClient = useQueryClient();
  useAction(
    () => ({
      descriptor: {
        key: "agents.set",
        kind: ACTION_KINDS.write,
        description: "Set the project's default Coordinator, Builder or Reviewer, or take it off.",
        arguments: {
          type: "object",
          properties: {
            role: { type: "string", enum: Object.values(SEAT_ROLES), description: "Which default." },
            seat: { type: "string", enum: [NO_SEAT, ...seats], description: "`host` or `host/connection`, then `model <id>` if any; empty takes the default off." },
            effort: { type: "string", description: "The effort the model works at, of those it takes; left out, the model's own." },
          },
          required: ["role", "seat"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const result = await setRoleDefault(projectId, args.role as SeatRole, withEffort(seatOfChoice(textArgument(args.seat)), args.effort));
        await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.workers(projectId) });
        return result;
      },
    }),
    [projectId, seats.join("|")],
  );
};
