import type { BoardChange, BoardDetail, BoardRefusal } from "@contracts/board";
import { BOARD_ERROR_CODES, BOARD_PATHS } from "@contracts/board";
import { QUERY_KEYS } from "@core/constants";
import { ApiError, getJson, sendJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { PERSON_CLICK } from "@shared/delegation/api";
import { useQuery } from "@tanstack/react-query";

const boardPath = (projectId: string, planKey: string) => fillPath(BOARD_PATHS.board, { projectId, planKey });

/** A plan's board as it stands; the server makes it on first read. */
export const useBoard = (projectId: string, planKey: string) =>
  useQuery({ queryKey: QUERY_KEYS.board(projectId, planKey), queryFn: () => getJson<BoardDetail>(boardPath(projectId, planKey)) });

/** Sends one change, made from the board revision it names, and answers the board after it. `byPerson` marks the person's own click, which a dispatch needs unless a delegation allows it. */
export const changeBoard = (projectId: string, planKey: string, change: BoardChange, byPerson: boolean) =>
  sendJson<BoardDetail>(boardPath(projectId, planKey), "POST", change, undefined, byPerson ? PERSON_CLICK : {});

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

export const isBoard = (value: unknown): value is BoardDetail => isRecord(value) && typeof value.revision === "number" && Array.isArray(value.proposals);

const REFUSAL_CODES: readonly string[] = Object.values(BOARD_ERROR_CODES);

/** Why the board refused a change, with the board as it stands; null for any other failure. */
export const refusalOf = (error: unknown): BoardRefusal | null => {
  if (!(error instanceof ApiError) || !isRecord(error.body)) return null;
  const { body } = error;
  if (typeof body.error !== "string" || !REFUSAL_CODES.includes(body.error) || !isBoard(body.board)) return null;
  return body as unknown as BoardRefusal;
};
