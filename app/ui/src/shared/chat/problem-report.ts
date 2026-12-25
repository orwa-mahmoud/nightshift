import type { ProblemReportResponse } from "@contracts/health";

type Listener = () => void;

let shown: ProblemReportResponse | null = null;
const listeners = new Set<Listener>();

const tell = () => {
  for (const listener of listeners) listener();
};

/** The report the dialog shows; null when none is open. */
export const shownReport = (): ProblemReportResponse | null => shown;

export const subscribeReport = (listener: Listener): (() => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

/** Opens the dialog with the exact text of the report. Nothing is opened on GitHub. */
export const showReport = (report: ProblemReportResponse): void => {
  shown = report;
  tell();
};

export const hideReport = (): void => {
  shown = null;
  tell();
};
