import type { AgentInfo } from "@contracts/agents";
import type { CharacterSeat } from "@contracts/characters";
import type { ChangeSessionRequest, ChatSessionSummary } from "@contracts/chat";
import type { ShiftSummary } from "@contracts/shifts";
import { chatHost, isOffered, readAgents, readyHost } from "@shared/agents/use-agents";
import type { SessionsResponse } from "@shared/chat/api";
import { latestOf } from "@shared/chat/use-project-session";
import type { QueryClient } from "@tanstack/react-query";

/** What a conversation not started yet will start on. */
export interface Chosen {
  readonly host: string | null;
  readonly connection: string | null;
  readonly model: string | null;
  readonly effort: string | null;
}

export const NOTHING_CHOSEN: Chosen = { host: null, connection: null, model: null, effort: null };

/**
 * The shift a new shift session is for: the one its place named, the one the person picked while it is
 * still going, or the only one going; null while the person still has to pick.
 */
export const shiftFor = (shiftId: string | undefined, going: readonly ShiftSummary[], pickedShift: string | null): string | null => {
  if (shiftId !== undefined) return shiftId;
  if (going.some((shift) => shift.id === pickedShift)) return pickedShift;
  return going.length === 1 ? (going[0]?.id ?? null) : null;
};

/** What a new conversation starts on when the person has picked nothing: the agent and model they spoke with last, while that agent can be spoken with. One whose connection is no longer theirs starts on the agent's own defaults. */
export const startingChoice = (sessions: readonly ChatSessionSummary[], agents: readonly AgentInfo[]): Chosen => {
  const latest = latestOf(sessions);
  if (latest === null) return NOTHING_CHOSEN;
  const { host, connection, model, effort } = latest;
  if (chatHost(agents, host) !== host) return NOTHING_CHOSEN;
  const agent = agents.find((each) => each.host === host);
  const isGone = connection !== null && agent !== undefined && !agent.connections.some((each) => each.id === connection && isOffered(each));
  return isGone ? { ...NOTHING_CHOSEN, host } : { host, connection, model, effort };
};

/** What a new conversation starts on when it is sent before the agents have answered: each is waited for, so it is never one that cannot be spoken with. */
export const seatOnceAsked = async (client: QueryClient, listed: SessionsResponse | undefined): Promise<Chosen> => {
  const agents = await readAgents(client);
  const last = startingChoice(listed?.sessions ?? [], agents);
  return last.host === null ? { ...last, host: readyHost(listed?.hosts ?? [], agents) } : last;
};

/**
 * What a conversation not started yet starts on after `update`. Another agent starts on the
 * connection named with it, else its default one, with its own model and effort; another connection
 * on its own models.
 */
export const nextChosen = (chosen: Chosen, update: ChangeSessionRequest): Chosen => {
  if (update.host !== undefined) return { ...NOTHING_CHOSEN, host: update.host, connection: update.connection ?? null };
  if (update.connection !== undefined) return { ...chosen, connection: update.connection, model: null, effort: null };
  return { ...chosen, ...(update.model === undefined ? {} : { model: update.model }), ...(update.effort === undefined ? {} : { effort: update.effort }) };
};

/** The change that moves a conversation onto a seat: to another agent, every part of the seat; on the same agent, only the parts that differ. */
export const seatChangeOf = (session: Pick<ChatSessionSummary, "host" | "connection" | "model" | "effort">, seat: CharacterSeat): ChangeSessionRequest => {
  if (seat.host !== session.host) return { host: seat.host, connection: seat.connection, model: seat.model, effort: seat.effort };
  return {
    ...(seat.connection === session.connection ? {} : { connection: seat.connection }),
    ...(seat.model === session.model ? {} : { model: seat.model }),
    ...(seat.effort === session.effort ? {} : { effort: seat.effort }),
  };
};

/** The connection a switch lands on: the connection asked for, the new agent's default, or the one the conversation has. */
export const destinationConnection = (update: ChangeSessionRequest, session: ChatSessionSummary | null): string | null => {
  if (update.connection !== undefined) return update.connection;
  if (update.host !== undefined) return null;
  return session?.connection ?? null;
};

/** The model a switch lands on: the model asked for, the destination's default when the agent or connection moves, or the one the conversation has. */
export const destinationModel = (update: ChangeSessionRequest, moves: boolean, session: ChatSessionSummary | null): string | null => {
  if (update.model !== undefined) return update.model;
  if (moves) return null;
  return session?.model ?? null;
};
