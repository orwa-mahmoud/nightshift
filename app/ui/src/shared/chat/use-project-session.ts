import type { ChatSessionSummary, SessionPurpose } from "@contracts/chat";
import { seatFrom } from "@shared/agents/seat-from";
import { chatHost, pluginHost, readAgents, useAgents } from "@shared/agents/use-agents";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { AgentInfo } from "@contracts/agents";
import { ApiError } from "../api/client";
import { useFailureText } from "../api/failure";
import { type Planning, startsPlanning } from "../planning/planning";
import { sendMessage, startSession, useSessions } from "./api";
import { useChatPanel } from "./panel";

/** The conversation begun last. */
export const latestOf = (sessions: readonly ChatSessionSummary[]): ChatSessionSummary | null => sessions.reduce<ChatSessionSummary | null>((latest, each) => (latest === null || each.createdAt > latest.createdAt ? each : latest), null);

/** What a conversation begins with: its first message, and how it plans when the person chose that. */
export type FirstMessage = string | { readonly message: string; readonly planning: Planning };

/**
 * Starts a conversation about a project with its first message, and opens it in the panel. It runs
 * on the agent and model the person spoke with last, when that agent can run it.
 * `needsAgent` is what a person is told when no agent can; `plugin` is false for one that needs only
 * the app's own tools.
 */
export const useProjectSession = (projectId: string, purpose: SessionPurpose, needsAgent: string, { plugin = true }: { readonly plugin?: boolean } = {}) => {
  const failureText = useFailureText();
  const queryClient = useQueryClient();
  const { agents } = useAgents();
  const panel = useChatPanel();
  const sessions = useSessions();
  const hostOf = plugin ? pluginHost : chatHost;
  const start = useMutation({
    mutationFn: async (first: FirstMessage) => {
      const { message, planning } = typeof first === "string" ? { message: first, planning: null } : first;
      const latest = latestOf(sessions.data?.sessions ?? []);
      // The agents take seconds to answer, so none that can is only true once all of them were asked.
      const host = hostOf(agents, latest?.host) ?? hostOf(await readAgents(queryClient), latest?.host);
      if (host === null) throw new Error(needsAgent);
      const session = await startSession({ ...(latest?.host === host ? seatFrom(latest) : { host }), purpose, projectId, ...(planning === null ? {} : startsPlanning(planning)) });
      await sendMessage(session.id, message);
      panel.open({ sessionId: session.id });
      return session.id;
    },
  });
  const latestHost = latestOf(sessions.data?.sessions ?? [])?.host;
  const host = hostOf(agents, latestHost);
  /** The agent it would start on, as far as the agents have answered; null while none can. */
  const agent: AgentInfo | null = agents.find((each) => each.host === host) ?? null;
  /** Why it did not start: the server's reason in the person's words, or the error's own; null when nothing failed. */
  const failure = start.error instanceof ApiError ? failureText(start.error) : (start.error?.message ?? null);
  return { start, failure, agent };
};
