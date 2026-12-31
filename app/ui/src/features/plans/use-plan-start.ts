import { ACTION_KINDS } from "@contracts/catalog";
import type { Plan } from "@contracts/plans";
import { QUERY_KEYS } from "@core/constants";
import { enumOf, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { startSeatOfChoice, withEffort } from "@shared/agents/seat-choice";
import { readStartOptions, startPlan } from "./api";
import type { UnwatchedStart } from "./StartedUnwatched";

interface PlanToStart {
  readonly projectId: string;
  readonly planKey: string;
  readonly plan: Plan | undefined;
  /** The seat the plan itself names for its Coordinator. */
  readonly planSeat: string | null;
  /** The seats a shift can start on. */
  readonly startSeats: readonly string[];
}

interface Started {
  readonly shiftId: string;
  /** A watchman looks after it. */
  readonly watched: boolean;
}

/** Starting the plan as a shift: the action that does it, and what became of the last start asked for on the page. */
export const usePlanStart = ({ projectId, planKey, plan, planSeat, startSeats }: PlanToStart) => {
  const queryClient = useQueryClient();
  const { click, busy, error, code } = useClick();
  const [unwatched, setUnwatched] = useState<UnwatchedStart | null>(null);
  const started = useRef<Started | null>(null);

  useAction(
    () => ({
      descriptor: {
        key: "plan.start",
        kind: ACTION_KINDS.write,
        description: "Start the open plan as a shift of its own, in the background. Without a seat it starts on the coordinator the plan names, else the project's Coordinator default; without a branch, on a new one the Coordinator names; without settings, on the project's own rules.",
        arguments: {
          type: "object",
          properties: {
            seat: { type: "string", enum: enumOf(startSeats), description: "`host` or `host/connection`, then `model <id>` when chosen." },
            effort: { type: "string", description: "The effort the seat's model works at, of those it takes; left out, the model's own." },
            branch: { type: "string", description: "The branch to work on, used as written; left out, the Coordinator names it from the plan." },
            branchInstruction: { type: "string", description: "How the Coordinator should name the branch, in the person's words; only without branch." },
            settings: { type: "string", description: "The member settings the shift reads, by name." },
            profile: { type: "string", description: "The profile, by its key, that a plan without one takes a copy of; left out, the shift takes the project's settings." },
            trustFolder: { type: "boolean", description: "Only when the person said they trust the project's folder, after a start answered folder-untrusted: the agent may then run code there." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      isAvailable: () => plan !== undefined,
      run: async (args, _signal, _onBehalf, byPerson) => {
        const named = textArgument(args.seat) || (planSeat ?? "");
        const coordinator = named === "" ? (await readStartOptions(projectId, planKey)).coordinator : null;
        if (coordinator?.host === "") throw new Error("the project has no coordinator default; name the seat the shift starts on");
        const seat = withEffort(coordinator ?? startSeatOfChoice(named), args.effort);
        const result = await startPlan(projectId, planKey, { seat, branch: textArgument(args.branch) || null, branchInstruction: textArgument(args.branchInstruction), settings: textArgument(args.settings) || null, profile: textArgument(args.profile), trustFolder: args.trustFolder === true }, byPerson);
        started.current = { shiftId: result.shiftId, watched: result.unwatched === undefined };
        if (result.unwatched !== undefined) setUnwatched({ shiftId: result.shiftId, why: result.unwatched });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        return result;
      },
    }),
    [projectId, planKey, plan?.name, planSeat, startSeats.join("|")],
  );

  /** Starts it as the person asked; null when it did not start. */
  const begin = async (args: Readonly<Record<string, unknown>>): Promise<Started | null> => ((await click("plan.start", args)) ? started.current : null);
  return { begin, busy, error, code, unwatched };
};
