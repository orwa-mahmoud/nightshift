import { type BoardDetail, BOARD_ERROR_CODES } from "@contracts/board";
import { QUERY_KEYS } from "@core/constants";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { changeBoard, refusalOf } from "./api";
import type { BoardEdit } from "./requests";
import { takeAnswer } from "@shared/api/take-answer";

/** The changes that write the plan, or start it as a shift. */
const PLAN_CHANGES: ReadonlySet<BoardEdit["op"]> = new Set<BoardEdit["op"]>(["accept", "moveItem", "dispatch"]);

/**
 * Sends one change to the board, made from the board revision the screen holds, and keeps the
 * board the answer carries: the board after the change, or the board as it stands when the change
 * was refused for being made from an older one. A change that reaches the plan is done once the plan
 * is read again, so the next one is made from the plan as it stands; a dispatch reads the shifts
 * again too. `byPerson` marks the person's own click; a dispatch without it is a representative's,
 * weighed against the delegations.
 */
export const useBoardChange = (projectId: string, planKey: string) => {
  const queryClient = useQueryClient();
  return useCallback(
    async (edit: BoardEdit, byPerson = false): Promise<BoardDetail> => {
      const key = QUERY_KEYS.board(projectId, planKey);
      const current = queryClient.getQueryData<BoardDetail>(key);
      if (current === undefined) throw new Error(`the board of plan ${planKey} has not been read yet`);
      let answered: BoardDetail | null = null;
      try {
        answered = await changeBoard(projectId, planKey, { ...edit, boardRevision: current.revision }, byPerson);
        return answered;
      } catch (cause) {
        const refusal = refusalOf(cause);
        answered = refusal?.board ?? null;
        if (refusal?.error === BOARD_ERROR_CODES.planChanged) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.plan(projectId, planKey) });
        throw cause;
      } finally {
        if (answered === null) void queryClient.invalidateQueries({ queryKey: key });
        else takeAnswer(queryClient, key, answered);
        if (edit.op === "dispatch") void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.shifts(projectId) });
        if (PLAN_CHANGES.has(edit.op)) await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.plan(projectId, planKey) });
      }
    },
    [queryClient, projectId, planKey],
  );
};

export type BoardChanger = ReturnType<typeof useBoardChange>;
