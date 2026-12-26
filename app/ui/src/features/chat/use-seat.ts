import type { AgentInfo } from "@contracts/agents";
import type { ChangeSessionRequest, ChatSessionSummary } from "@contracts/chat";
import { connectionOf, readyHost, useAgents } from "@shared/agents/use-agents";
import type { useSessions } from "@shared/chat/api";
import { contextOf, windowFor } from "@shared/chat/context";
import { useMemo, useState } from "react";
import { type Chosen, nextChosen, startingChoice } from "./session-choice";

/** The person's own window for a model on one agent's connection, when they set one or the agent lists one. */
const ownWindowOf = (agents: readonly AgentInfo[], host: string | null, connectionId: string | null, modelId: string | null): number | null => {
  const agent = agents.find((candidate) => candidate.host === host);
  const connection = agent === undefined ? undefined : connectionOf(agent, connectionId);
  return connection?.models.find((model) => model.id === modelId)?.contextWindow ?? null;
};

interface Props {
  /** The conversation; null until it is read or started. */
  readonly session: ChatSessionSummary | null;
  /** Whether a conversation is begun here, on what the person chooses. */
  readonly startsHere: boolean;
  readonly events: Parameters<typeof contextOf>[0];
  readonly sessions: ReturnType<typeof useSessions>;
}

/** What a conversation runs on, or will start on, and the room it takes there. */
export const useSeat = ({ session, startsHere, events, sessions }: Props) => {
  const [picked, setPicked] = useState<Chosen | null>(null);
  const { overview, entries: readings, agents } = useAgents();
  /** What a conversation not started yet will start on. */
  const chosen = useMemo(() => picked ?? startingChoice(sessions.data?.sessions ?? [], agents), [picked, sessions.data, agents]);
  /** The agent it runs on: its own once it is read, or the one a conversation begun here starts on. */
  const host = session?.host ?? (startsHere ? (chosen.host ?? readyHost(sessions.data?.hosts ?? [], agents)) : null);
  // The room the conversation takes, from what its host reported, against the window that applies.
  const context = useMemo(() => contextOf(events), [events]);
  const ownWindow = (agentHost: string | null, connectionId: string | null, modelId: string | null): number | null => ownWindowOf(agents, agentHost, connectionId, modelId);
  /** Where the conversation sits: on what it was started on, or on what the person chose for it before it starts. */
  const seat = session ?? chosen;
  const model = seat.model ?? context.model;
  return {
    readings,
    chosen,
    host,
    /** Nothing was picked and some agent has not answered yet, so what the conversation starts on is not known. */
    isAsking: picked === null && chosen.host === null && (overview.isPending || readings.some(({ query }) => query.isPending)),
    seat,
    model,
    context,
    ownWindow,
    window: windowFor(ownWindow(host, seat.connection, model), context.hostWindow, model),
    /** The agent itself, once it has answered. */
    agent: agents.find((agent) => agent.host === host) ?? null,
    canCompact: agents.find((agent) => agent.host === host)?.capabilities.chatCompact ?? false,
    /** Chooses for a conversation that has not started. */
    choose: (update: ChangeSessionRequest) => { setPicked(nextChosen(chosen, update)); },
  };
};
