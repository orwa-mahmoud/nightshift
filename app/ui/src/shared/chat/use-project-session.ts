import type { ChatSessionSummary, SessionPurpose } from "@contracts/chat";
import type { SkillRef } from "@contracts/skills";
import { seatFrom } from "@shared/agents/seat-from";
import { chatHost, pluginHost, readAgents, useAgents } from "@shared/agents/use-agents";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ApiError } from "../api/client";
import { useFailureText } from "../api/failure";
import { sendMessage, startSession, useSessions } from "./api";
import { useChatPanel } from "./panel";

/** The conversation begun last. */
export const latestOf = (sessions: readonly ChatSessionSummary[]): ChatSessionSummary | null => sessions.reduce<ChatSessionSummary | null>((latest, each) => (latest === null || each.createdAt > latest.createdAt ? each : latest), null);

/** What a conversation begins with: its first message, and the skills the person chose for it. */
export interface FirstMessage {
  readonly message: string;
  readonly skills?: readonly SkillRef[];
}

/**
 * The agent and model a new conversation runs on: those the person spoke with last, when that agent
 * can run it, else one that can; null when none can. `plugin` is false for a conversation that needs
 * only the app's own tools.
 */
export const useStartingSeat = ({ plugin = true }: { readonly plugin?: boolean } = {}) => {
  const queryClient = useQueryClient();
  const { agents } = useAgents();
  const sessions = useSessions();
  const hostOf = plugin ? pluginHost : chatHost;
  return async () => {
    const latest = latestOf(sessions.data?.sessions ?? []);
    // The agents take seconds to answer, so none that can is only true once all of them were asked.
    const host = hostOf(agents, latest?.host) ?? hostOf(await readAgents(queryClient), latest?.host);
    if (host === null) return null;
    return latest?.host === host ? seatFrom(latest) : { host };
  };
};

/**
 * Starts a conversation about a project with its first message, and opens it in the panel. It runs
 * on the agent and model the person spoke with last, when that agent can run it.
 * `needsAgent` is what a person is told when no agent can; `plugin` is false for one that needs only
 * the app's own tools.
 */
export const useProjectSession = (projectId: string, purpose: SessionPurpose, needsAgent: string, { plugin = true }: { readonly plugin?: boolean } = {}) => {
  const failureText = useFailureText();
  const panel = useChatPanel();
  const seatFor = useStartingSeat({ plugin });
  const start = useMutation({
    mutationFn: async (first: string | FirstMessage) => {
      const { message, skills = [] } = typeof first === "string" ? { message: first } : first;
      const seat = await seatFor();
      if (seat === null) throw new Error(needsAgent);
      const session = await startSession({ ...seat, purpose, projectId, ...(skills.length === 0 ? {} : { skills }) });
      await sendMessage(session.id, message);
      panel.open({ sessionId: session.id });
      return session.id;
    },
  });
  /** Why it did not start: the server's reason in the person's words, or the error's own; null when nothing failed. */
  const failure = start.error instanceof ApiError ? failureText(start.error) : (start.error?.message ?? null);
  return { start, failure };
};
