import { ACTION_KINDS } from "@contracts/catalog";
import { QUERY_KEYS } from "@core/constants";
import { readPlan, readStartOptions, startPlan } from "@features/plans/api";
import { stopShift } from "@features/shifts/api";
import { noted, useSeatAsked } from "@shared/agents/use-seat-asked";
import { requiredTextArgument, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { REPRESENTATIVE_KEYS, shiftPagePath } from "@shared/delegation/guidance";
import { useQueryClient } from "@tanstack/react-query";
import { useLocation } from "react-router";
import { reportOf } from "../shift-report";
import { PROJECT, SHIFT, schema, useDispatchAllowed, useShowPage } from "./place";
import { useTellShift } from "./use-shift-reports";

/** Starting and stopping a shift. */
export const useShiftWork = (): void => {
  const { pathname } = useLocation();
  const allowed = useDispatchAllowed();
  const show = useShowPage();
  const tellShift = useTellShift();
  const queryClient = useQueryClient();
  const shiftSeat = useSeatAsked("shift");

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.startShift,
        kind: ACTION_KINDS.write,
        description: "Start a waiting plan of a project as a shift, in the background, and take the person to the live shift. Left out, the agent is the plan's own, else the project's Coordinator, and the Coordinator names the branch, as branchInstruction says when given. Before it, offer to try an agent whose sign-in cannot be read. Answers with the shift it began and its Floor; report its actual result with the report action.",
        arguments: schema(
          {
            projectId: PROJECT,
            planKey: { type: "string", description: "The waiting plan, by key." },
            branch: { type: "string", description: "The branch to work on, used as written; left out, the Coordinator names it from the plan." },
            branchInstruction: { type: "string", description: "How the Coordinator should name the branch, in the person's words; only without branch." },
            host: { type: "string", description: "The agent that coordinates; left out, the plan's own." },
            model: { type: "string", description: "A model of the agent in host; left out, its default." },
            trustFolder: { type: "boolean", description: "Only when the person said they trust the project's folder, after a start answered folder-untrusted: the agent may then run code there." },
          },
          ["projectId", "planKey"],
        ),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: async (args, _signal, onBehalf) => {
        const projectId = requiredTextArgument(args, "projectId");
        const planKey = requiredTextArgument(args, "planKey");
        const [{ plan }, options] = await Promise.all([readPlan(projectId, planKey), readStartOptions(projectId, planKey)]);
        if (options.planRoomOpen) throw new Error("the project's plan room is open, and no shift starts while it is; the person leaves it in the plan's Start window");
        const host = textArgument(args.host);
        const model = textArgument(args.model);
        if (host === "" && model !== "") throw new Error("model needs host: name the agent that runs it");
        const own = [plan.team.coordinator, plan.roles.builder].find((said) => said?.host !== undefined) ?? options.coordinator;
        // Only a seat the call names is checked: the plan's own runs as the plan says it.
        const { seat, note } = host === "" ? { seat: own, note: null } : shiftSeat({ host, ...(model === "" ? {} : { model }) });
        if (seat.host === undefined || seat.host === "") throw new Error("neither the plan nor the project names an agent to start on; ask which one");
        const result = await startPlan(projectId, planKey, { seat: { ...seat, host: seat.host }, branch: textArgument(args.branch) || null, branchInstruction: textArgument(args.branchInstruction), settings: null, trustFolder: args.trustFolder === true });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        const link = shiftPagePath(projectId, result.shiftId, false);
        await show(link, link, onBehalf);
        return { ...result, link, floor: shiftPagePath(projectId, result.shiftId, true), say: "The same work shows in 3D on the Floor; offer it.", ...noted([note]) };
      },
    }),
    [pathname, shiftSeat],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.stopShift,
        kind: ACTION_KINDS.destructive,
        description: "Issue a stop-work order to one shift of a project; unfinished items stay open. Answers with what the shift came to, read once it stopped.",
        arguments: schema({ projectId: PROJECT, shiftId: SHIFT, reason: { type: "string", description: "Why, in one line; empty for none." } }, ["projectId", "shiftId"]),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const reason = textArgument(args.reason);
        const result = await stopShift(projectId, requiredTextArgument(args, "shiftId"), reason === "" ? null : reason);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        return { ...result, ...(await tellShift(args, reportOf)) };
      },
    }),
    [pathname],
  );
};
