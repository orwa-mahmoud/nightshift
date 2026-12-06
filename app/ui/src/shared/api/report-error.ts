import type { ClientErrorReport } from "@contracts/settings";
import { SETTINGS_PATHS } from "@contracts/settings";

/** Sends a screen's failure to the server's log, and keeps the full error in the browser console. */
export const reportError = (error: unknown, path: string): void => {
  console.error(error);
  const report: ClientErrorReport = {
    message: error instanceof Error ? error.message : String(error),
    stack: error instanceof Error ? (error.stack ?? null) : null,
    path,
  };
  void fetch(SETTINGS_PATHS.clientErrors, {
    method: "POST",
    credentials: "same-origin",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(report),
  }).catch((sendError: unknown) => { console.error("reporting the error to the app's log failed", sendError); });
};
