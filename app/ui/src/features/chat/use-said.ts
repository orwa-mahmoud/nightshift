import { AGENT_SESSION_PATHS, SESSION_STANDINGS, type OpenedSession, type SaidEvent, type SessionSaidResponse, type ShowSessionRequest } from "@contracts/agent-sessions";
import type { KeptEvent } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { getJson, sendJson } from "@shared/api/client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

/** How often new steps are asked for: of a session at work, and of one that may be taken up again elsewhere. */
const FOLLOW_EVERY_MS = 2 * SECOND_MS;
const LOOK_EVERY_MS = 15 * SECOND_MS;

/** What is read of a session so far. */
export interface Said extends Omit<SessionSaidResponse, "part"> {
  /** What was said, in order; null when it cannot be read. */
  readonly events: readonly KeptEvent[] | null;
  /** The place where what is not read yet, before all this, ends; null when this begins the session. */
  readonly before: string | null;
  readonly end: string | null;
}

/** The events as a conversation keeps them, the first numbered `seq`. The record of an agent numbers none. */
const numbered = (events: readonly SaidEvent[], seq: number): KeptEvent[] => events.map((one, index) => ({ ...one, seq: seq + index, turn: 0 }));

const read = ({ agent, id }: ShowSessionRequest, place: Readonly<Record<string, string>>, signal?: AbortSignal) =>
  getJson<SessionSaidResponse>(`${AGENT_SESSION_PATHS.said}?${new URLSearchParams({ agent, id, ...place }).toString()}`, signal);

/** What is held once the newest part, asked for from `after`, came. */
export const withNewest = (held: Said | undefined, { part, ...about }: SessionSaidResponse, after: string | null): Said => {
  const goesOn = held !== undefined && part !== null && !part.afresh && held.end === after;
  if (!goesOn) return { ...about, events: part === null ? null : numbered(part.events, 0), before: part?.before ?? null, end: part?.end ?? null };
  const events = held.events ?? [];
  return { ...about, events: part.events.length === 0 ? held.events : [...events, ...numbered(part.events, (events.at(-1)?.seq ?? -1) + 1)], before: held.before, end: part.end };
};

/** What is held once the part before all of it came. */
export const withEarlier = (held: Said, { part }: SessionSaidResponse): Said => {
  if (part === null) return held;
  const events = held.events ?? [];
  return { ...held, events: [...numbered(part.events, (events[0]?.seq ?? 0) - part.events.length), ...events], before: part.before };
};

const isAtWork = ({ standing }: Said): boolean => standing.kind === SESSION_STANDINGS.elsewhere || standing.kind === SESSION_STANDINGS.shift;

/** One session of an agent, read from its end, back as far as the person asks and on as it grows. It is held only while it is on screen. */
export const useSaid = (session: ShowSessionRequest) => {
  const queryClient = useQueryClient();
  const queryKey = QUERY_KEYS.agentSession(session.agent, session.id);
  const held = () => queryClient.getQueryData<Said>(queryKey);
  const said = useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const after = held()?.end ?? null;
      // A record that does not grow is read once, and where the session stands is asked again all the same.
      const place = after === null ? {} : { after };
      const newest = await read(session, place, signal);
      const now = held();
      return after === null && now !== undefined ? { ...now, standing: newest.standing } : withNewest(now, newest, after);
    },
    staleTime: 0,
    gcTime: 0,
    refetchInterval: ({ state }) => (state.data !== undefined && isAtWork(state.data) ? FOLLOW_EVERY_MS : LOOK_EVERY_MS),
  });
  const earlier = useMutation({
    mutationFn: (before: string) => read(session, { before }),
    onSuccess: (part, before) => {
      queryClient.setQueryData<Said>(queryKey, (now) => (now?.before === before ? withEarlier(now, part) : now));
    },
  });
  return { said, earlier };
};

/** Opens a session that has ended as a chat that goes on with it. */
export const openAsChat = (session: ShowSessionRequest) => sendJson<OpenedSession>(AGENT_SESSION_PATHS.open, "POST", session);
