import { sessionWindowPath } from "./paths";

const WINDOW_FEATURES = "popup,width=480,height=760";

/** Opens a conversation in a window of its own, one window per conversation. */
export const openSessionWindow = (sessionId: string): void => {
  window.open(sessionWindowPath(sessionId), `nightshift-session-${sessionId}`, WINDOW_FEATURES);
};
