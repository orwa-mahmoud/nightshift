import type { ProblemReportResponse } from "@contracts/health";
import { Listeners } from "@core/listeners";

let shown: ProblemReportResponse | null = null;
const listeners = new Listeners();

/** The report the dialog shows; null when none is open. */
export const shownReport = (): ProblemReportResponse | null => shown;

export const subscribeReport = listeners.subscribe;

/** Opens the dialog with the exact text of the report. Nothing is opened on GitHub. */
export const showReport = (report: ProblemReportResponse): void => {
  shown = report;
  listeners.tell();
};

export const hideReport = (): void => {
  shown = null;
  listeners.tell();
};
