import type { OnBehalf } from "@contracts/delegation";
import { SESSIONS_PAGE_PATHS } from "@features/chat/paths";
import { useChatPanel } from "@shared/chat/panel";
import { useCallback } from "react";
import { matchPath } from "react-router";

/**
 * Keeps the conversation that moves the screen beside the page it moves to: one filling the window
 * steps into the panel, as a click on one of its links does.
 */
export const useBeside = (): ((onBehalf: OnBehalf) => void) => {
  const { open, expanded, toggleExpanded } = useChatPanel();
  return useCallback(
    ({ agent }) => {
      if (agent === null) return;
      if (matchPath(SESSIONS_PAGE_PATHS.session, window.location.pathname)?.params.sessionId === agent.sessionId) open({ sessionId: agent.sessionId });
      else if (expanded) toggleExpanded();
    },
    [open, expanded, toggleExpanded],
  );
};
