import type { BlockContext } from "@shared/markdown/Blocks";
import { useChatPanel } from "@shared/chat/panel";
import { isAppPath } from "@shared/delegation/guidance";
import { useMemo } from "react";
import type { ChatPlace } from "./chat-place";

/**
 * How a reply's links to the app's own pages open: in this window, with the conversation kept
 * beside the page they open. A conversation in a window of its own stays there.
 */
export const useAppLinks = (place: ChatPlace, sessionId: string | null): BlockContext => {
  const panel = useChatPanel();
  const { expanded, toggleExpanded, open } = panel;
  return useMemo(
    () => ({
      link: (href) => {
        if (!isAppPath(href)) return null;
        if (place === "window") return { href };
        return {
          path: href,
          onFollow: () => {
            if (place === "page" && sessionId !== null) open({ sessionId });
            if (place === "panel" && expanded) toggleExpanded();
          },
        };
      },
    }),
    [place, sessionId, expanded, toggleExpanded, open],
  );
};
