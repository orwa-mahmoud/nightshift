import { type ActionKind, NO_ARGUMENTS } from "@contracts/catalog";
import type { ShiftDetail } from "@contracts/shifts";
import { projectIdField, requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { explained } from "@shared/plans/changed-meanwhile";
import { projectShiftPath } from "@shared/project-tabs";
import { useQueryClient } from "@tanstack/react-query";
import { refreshAfterArchiving } from "./ArchiveShift";

export type Arguments = Readonly<Record<string, unknown>>;

export const SHIFT = { type: "string", description: "The shift's id, as its link and the look-ups give it." } as const;

/** What an agent is told of the items after it changed them. */
export const itemsTold = (projectId: string, shift: ShiftDetail) => ({
  projectId,
  shiftId: shift.id,
  link: projectShiftPath(projectId, shift.id),
  items: shift.items.map(({ number, id, title, state, revision }) => ({ number, id, title, state, revision })),
});

/** An action that changes the list of the started shift its arguments name and `told` says what its agent hears of it. */
export const useListAction = <Changed = ShiftDetail,>(key: string, kind: ActionKind, description: string, properties: Arguments, required: readonly string[], change: (projectId: string, shiftId: string, args: Arguments) => Promise<Changed>, told: (projectId: string, changed: Changed) => unknown): void => {
  const client = useQueryClient();
  useAction(
    () => ({
      descriptor: {
        key,
        kind,
        description,
        projectArgument: "projectId",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { projectId: projectIdField(), shiftId: SHIFT, ...properties }, required: ["projectId", "shiftId", ...required], additionalProperties: false },
      },
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        try {
          return await told(projectId, await change(projectId, requiredTextArgument(args, "shiftId"), args));
        } catch (error) {
          throw explained(error);
        } finally {
          refreshAfterArchiving(client, projectId);
        }
      },
    }),
    [client],
  );
};
