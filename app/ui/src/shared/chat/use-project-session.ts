import type { ChatSessionSummary, SessionPurpose } from "@contracts/chat";
import { seatFrom } from "@shared/agents/seat-from";
import { chatHost, pluginHost, useAgents } from "@shared/agents/use-agents";
import { useMutation } from "@tanstack/react-query";
import { ApiError } from "../api/client";
import { useFailureText } from "../api/failure";
import { sendMessage, startSession, useSessions } from "./api";
import { useChatPanel } from "./panel";

/** The conversation begun last. */
export const latestOf = (sessions: readonly ChatSessionSummary[]): ChatSessionSummary | null => sessions.reduce<ChatSessionSummary | null>((latest, each) => (latest === null || each.createdAt > latest.createdAt ? each : latest), null);

/**
 * Starts a conversation about a project with its first message, and opens it in the panel. It runs
 * on the agent and model the person spoke with last, when that agent can run it.
 * `needsAgent` is what a person is told when no agent can; `plugin` is false for one that needs only
 * the app's own tools.
 */
export const useProjectSession = (projectId: string, purpose: SessionPurpose, needsAgent: string, { plugin = true }: { readonly plugin?: boolean } = {}) => {
  const failureText = useFailureText();
  const { overview, entries, agents } = useAgents();
  const panel = useChatPanel();
  const sessions = useSessions();
  const hostOf = (last: string | null | undefined) => (plugin ? pluginHost : chatHost)(agents, last);
  const start = useMutation({
    mutationFn: async (message: string) => {
      const latest = latestOf(sessions.data?.sessions ?? []);
      const host = hostOf(latest?.host);
      if (host === null) throw new Error(needsAgent);
      const session = await startSession({ ...(latest?.host === host ? seatFrom(latest) : { host }), purpose, projectId });
      await sendMessage(session.id, message);
      panel.open({ sessionId: session.id });
      return session.id;
    },
  });
  /** Why it did not start: the server's reason in the person's words, or the error's own; null when nothing failed. */
  const failure = start.error instanceof ApiError ? failureText(start.error) : (start.error?.message ?? null);
  /** The agents have not all answered, and none that did can run it: whether one can is not known yet. */
  const looking = hostOf(null) === null && (overview.isPending || entries.some(({ query }) => query.isPending));
  return { start, failure, looking };
};
