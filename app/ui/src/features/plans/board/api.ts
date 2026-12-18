import type { BoardChange, BoardDetail, BoardRefusal, PlanChange } from "@contracts/board";
import { BOARD_ERROR_CODES, BOARD_PATHS, PLAN_CHANGE_KINDS } from "@contracts/board";
import { QUERY_KEYS } from "@core/constants";
import { ApiError, getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { useQuery } from "@tanstack/react-query";
import { isRecord } from "@shared/catalog/arguments";

const boardPath = (projectId: string, planKey: string) => fillPath(BOARD_PATHS.board, { projectId, planKey });

/** A plan's board as it stands; the server makes it on first read. */
export const useBoard = (projectId: string, planKey: string) =>
  useQuery({ queryKey: QUERY_KEYS.board(projectId, planKey), queryFn: ({ signal }) => getJson<BoardDetail>(boardPath(projectId, planKey), signal) });

/** Sends one change, made from the board revision it names, and answers the board after it. `byPerson` marks the person's own click, which a dispatch needs unless a delegation allows it. */
export const changeBoard = (projectId: string, planKey: string, change: BoardChange, byPerson: boolean) =>
  sendJson<BoardDetail>(boardPath(projectId, planKey), "POST", change, undefined, byPerson ? PERSON_CLICK : {});

export const isBoard = (value: unknown): value is BoardDetail => isRecord(value) && typeof value.revision === "number" && Array.isArray(value.proposals);

const isPlanChange = (value: unknown): value is PlanChange =>
  isRecord(value) &&
  Object.values<unknown>(PLAN_CHANGE_KINDS).includes(value.kind) &&
  (value.itemId === null || typeof value.itemId === "string") &&
  typeof value.title === "string";

/** Why the board refused a change, with the board as it stands; null for any other failure, or a refusal missing what its kind carries. */
export const refusalOf = (error: unknown): BoardRefusal | null => {
  if (!(error instanceof ApiError) || !isRecord(error.body)) return null;
  const { body } = error;
  const board = body.board;
  if (!isBoard(board)) return null;
  switch (body.error) {
    case BOARD_ERROR_CODES.boardChanged:
      return { error: body.error, board };
    case BOARD_ERROR_CODES.planChanged: {
      const plan = body.plan;
      return isRecord(plan) && typeof plan.revision === "string" && typeof plan.text === "string" ? { error: body.error, board, plan: { revision: plan.revision, text: plan.text } } : null;
    }
    case BOARD_ERROR_CODES.approvalOutdated: {
      const changes = body.changes;
      return Array.isArray(changes) && changes.every(isPlanChange) ? { error: body.error, board, changes } : null;
    }
    case BOARD_ERROR_CODES.notAuthorized:
      return typeof body.detail === "string" ? { error: body.error, board, detail: body.detail } : null;
    default:
      return null;
  }
};
