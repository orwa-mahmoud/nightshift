import type { ClientErrorReport } from "@contracts/settings";
import { SETTINGS_PATHS } from "@contracts/settings";
import { sessionHeaders } from "./session";

/** A thrown value in words: an error's message, else the value written out, so a thrown object is not "[object Object]". */
const messageOf = (error: unknown): string => {
  if (error instanceof Error) return error.message;
  if (typeof error !== "object" || error === null) return String(error);
  try {
    return JSON.stringify(error);
  } catch {
    // An object that cannot be written out, such as one that holds itself, is named by its kind.
    return Object.prototype.toString.call(error);
  }
};

/** Sends a screen's failure to the server's log, and keeps the full error in the browser console. */
export const reportError = (error: unknown, path: string): void => {
  console.error(error);
  const report: ClientErrorReport = {
    message: messageOf(error),
    stack: error instanceof Error ? (error.stack ?? null) : null,
    path,
  };
  void fetch(SETTINGS_PATHS.clientErrors, {
    method: "POST",
    credentials: "same-origin",
    headers: { ...sessionHeaders(), "content-type": "application/json" },
    body: JSON.stringify(report),
  }).catch((sendError: unknown) => { console.error("reporting the error to the app's log failed", sendError); });
};
