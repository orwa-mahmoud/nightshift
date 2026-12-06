import { ERROR_CODES, type ErrorCode } from "../../../contracts/api.js";

export class PlansError extends Error {
  constructor(readonly code: ErrorCode) {
    super(code);
    this.name = "PlansError";
  }
}

/** The HTTP status for a plans failure. Anything else is the server's own fault. */
export const plansHttpStatus = (code: ErrorCode): number => {
  switch (code) {
    case ERROR_CODES.unknownProject:
    case ERROR_CODES.notFound:
      return 404;
    case ERROR_CODES.invalidRequest:
      return 400;
    case ERROR_CODES.pluginMissing:
    case ERROR_CODES.nsRefused:
      return 409;
    default:
      return 500;
  }
};
