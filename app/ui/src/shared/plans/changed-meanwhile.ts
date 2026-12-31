import { ERROR_CODES } from "@contracts/api";
import { ApiError } from "../api/client";
import { isRecord, textArgument } from "../catalog/arguments";

/** Why an edit did not go through, with what the part says now when someone changed it since. */
export const explained = (error: unknown): unknown => {
  if (!(error instanceof ApiError) || error.code !== ERROR_CODES.planChanged || !isRecord(error.body)) return error;
  return new ApiError(error.code, error.status, error.path, error, `It now says:\n${textArgument(error.body.now)}`, error.body);
};
