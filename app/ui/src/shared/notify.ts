import { reportError } from "./api/report-error";

export const canNotify = (): boolean => typeof Notification !== "undefined";

/** Shows the browser's own notification. A phone's browser has the name and refuses to make one from a page; what it would say stands on the page too. */
export const notify = (title: string, options: NotificationOptions, place: string): void => {
  try {
    new Notification(title, options);
  } catch (error) {
    reportError(error, place);
  }
};
