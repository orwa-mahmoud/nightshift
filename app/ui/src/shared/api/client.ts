import type { ErrorBody, ErrorCode } from "@contracts/api";
import { ERROR_CODES } from "@contracts/api";

export const NETWORK_ERROR = "network";
export type ApiErrorCode = ErrorCode | typeof NETWORK_ERROR;

/** A failed call, carrying the code the server sent so the screen can say what went wrong. */
export class ApiError extends Error {
  constructor(
    readonly code: ApiErrorCode,
    readonly status: number,
    readonly path: string,
    cause?: unknown,
  ) {
    super(`${path} failed with ${status} (${code})`, { cause });
    this.name = "ApiError";
  }
}

const isErrorBody = (value: unknown): value is ErrorBody =>
  typeof value === "object" && value !== null && "error" in value && typeof value.error === "string";

const readBody = async (response: Response, path: string): Promise<unknown> => {
  try {
    return await response.json();
  } catch (error) {
    if (response.ok) throw new ApiError(ERROR_CODES.internal, response.status, path, error);
    return undefined;
  }
};

export const getJson = async <T>(path: string): Promise<T> => {
  let response: Response;
  try {
    response = await fetch(path, { credentials: "same-origin", headers: { accept: "application/json" } });
  } catch (error) {
    throw new ApiError(NETWORK_ERROR, 0, path, error);
  }
  const body = await readBody(response, path);
  if (!response.ok) throw new ApiError(isErrorBody(body) ? body.error : ERROR_CODES.internal, response.status, path);
  return body as T;
};
