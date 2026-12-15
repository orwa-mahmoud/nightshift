import type { SessionPurpose } from "@contracts/chat";
import { pluginHost, useAgents } from "@shared/agents/use-agents";
import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { ApiError } from "../api/client";
import { sendMessage, startSession } from "./api";
import { useChatPanel } from "./panel";

/**
 * Starts a conversation about a project with its first message, and opens it in the panel.
 * `needsAgent` is what a person is told when no agent has the Nightshift plugin.
 */
export const useProjectSession = (projectId: string, purpose: SessionPurpose, needsAgent: string) => {
  const { t } = useTranslation();
  const { agents } = useAgents();
  const panel = useChatPanel();
  const start = useMutation({
    mutationFn: async (message: string) => {
      const host = pluginHost(agents);
      if (host === null) throw new Error(needsAgent);
      const session = await startSession({ host, purpose, projectId });
      await sendMessage(session.id, message);
      panel.open({ sessionId: session.id });
      return session.id;
    },
  });
  /** Why it did not start: the server's reason in the person's words, or the error's own; null when nothing failed. */
  const failure = start.error instanceof ApiError ? t(`errors.${start.error.code}`) : (start.error?.message ?? null);
  return { start, failure };
};
