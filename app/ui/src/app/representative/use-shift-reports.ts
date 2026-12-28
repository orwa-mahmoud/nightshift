import { ACTION_KINDS } from "@contracts/catalog";
import type { ShiftDetail } from "@contracts/shifts";
import { type TimelineEvent, type TimelineResponse, TIMELINE_PATH } from "@contracts/timeline";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { requiredTextArgument, objectSchema } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { REPRESENTATIVE_KEYS, shiftPagePath } from "@shared/delegation/guidance";
import { shiftQuery } from "@shared/records/api";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { progressOf, reportOf } from "../shift-report";
import { PROJECT, SHIFT } from "./place";

/** What a representative says of a shift, read from its records and its moments when asked. */
export const useTellShift = () => {
  const queryClient = useQueryClient();
  return useCallback(async <T,>(args: Readonly<Record<string, unknown>>, told: (shift: ShiftDetail, events: readonly TimelineEvent[]) => T): Promise<T> => {
    const [projectId, shiftId] = [requiredTextArgument(args, "projectId"), requiredTextArgument(args, "shiftId")];
    const [shift, { events }] = await Promise.all([
      queryClient.query({ ...shiftQuery(projectId, shiftId), staleTime: 0 }),
      getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, shiftId })),
    ]);
    return told(shift, events);
  }, [queryClient]);
};

/** How far a shift is, and what it came to. */
export const useShiftReports = (): void => {
  const tellShift = useTellShift();

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.progress,
        kind: ACTION_KINDS.read,
        description: "How far one shift of a project is: its state, items open, ticked and stopped, the items in hand now, the first open one, and what each agent does now.",
        arguments: objectSchema({ projectId: PROJECT, shiftId: SHIFT }, ["projectId", "shiftId"]),
        projectArgument: "projectId",
      },
      run: (args) => tellShift(args, progressOf),
    }),
    [tellShift],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.report,
        kind: ACTION_KINDS.read,
        description: "What one shift of a project actually came to, read from its records: its state, each item's state and who it is meant for, what each agent does or why it left, and each check's result, with the link to the page that shows it. When the person asked for the result, open that page too, with the show action's results view.",
        arguments: objectSchema({ projectId: PROJECT, shiftId: SHIFT }, ["projectId", "shiftId"]),
        projectArgument: "projectId",
      },
      run: async (args) => ({ ...(await tellShift(args, reportOf)), link: shiftPagePath(requiredTextArgument(args, "projectId"), requiredTextArgument(args, "shiftId"), false) }),
    }),
    [tellShift],
  );
};
