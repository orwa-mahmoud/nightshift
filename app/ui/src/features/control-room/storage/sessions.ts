import type { AgentSession, AgentSessionsResponse, SessionAgent, SessionStore, TakenOutSessions } from "@contracts/agent-sessions";
import { type GroupBlock, groupBlocks } from "@shared/ui/treemap";

/** The least share of the picture a session needs to have a block of its own. */
const OWN_BLOCK = 0.004;

/** One thing on the disk that the picture shows: a session, or the files that sessions of one agent share. */
export type Kept = { readonly session: AgentSession } | { readonly store: SessionStore };

const bytesOf = (kept: Kept): number => ("session" in kept ? (kept.session.bytes ?? 0) : kept.store.bytes);

/** What every agent keeps, as blocks in proportion to the room each takes: every agent together, the largest first. */
export const sessionBlocks = (agents: readonly SessionAgent[], sessions: readonly AgentSession[], aspect: number): readonly GroupBlock<string, Kept>[] =>
  groupBlocks(
    agents.map(({ agent, stores }) => ({
      group: agent,
      parts: [...sessions.filter((session) => session.agent === agent).map((session) => ({ session })), ...stores.map((store) => ({ store }))],
    })),
    bytesOf,
    OWN_BLOCK,
    aspect,
  );

/** Tells one session from every other, whichever agent it is of. */
export const sessionKey = ({ agent, id }: Pick<AgentSession, "agent" | "id">): string => `${agent}/${id}`;

/** What is left of a look once the sessions that `moved` names are gone: neither they nor their room. */
export const without = (look: AgentSessionsResponse, moved: TakenOutSessions["moved"]): AgentSessionsResponse => {
  const gone = new Set(moved.map(sessionKey));
  const went = look.sessions.filter((session) => gone.has(sessionKey(session)));
  return {
    ...look,
    sessions: look.sessions.filter((session) => !gone.has(sessionKey(session))),
    agents: look.agents.map((of) => {
      const its = went.filter(({ agent }) => agent === of.agent);
      return { ...of, sessions: of.sessions - its.length, bytes: of.bytes - its.reduce((sum, { bytes }) => sum + (bytes ?? 0), 0) };
    }),
  };
};

/** Where the folder a session worked in stands, as the list filters by it. */
export const FOLDERS = { there: "there", gone: "gone", temporary: "temporary", unknown: "unknown" } as const;
export type Folder = (typeof FOLDERS)[keyof typeof FOLDERS];

export const folderOf = ({ project }: AgentSession): Folder => {
  if (project === null) return FOLDERS.unknown;
  if (project.gone) return FOLDERS.gone;
  return project.temporary ? FOLDERS.temporary : FOLDERS.there;
};

/** Whether a session runs, as the list filters by it. */
export const RUNNING = { yes: "yes", no: "no", unknown: "unknown" } as const;
export type Running = (typeof RUNNING)[keyof typeof RUNNING];

export const runningOf = ({ running }: AgentSession): Running => {
  if (running === null) return RUNNING.unknown;
  return running ? RUNNING.yes : RUNNING.no;
};

/** Whether a shift or a decision of Nightshift points to a session, as the list filters by it. */
export const POINTED = { somewhere: "somewhere", none: "none" } as const;
export type Pointed = (typeof POINTED)[keyof typeof POINTED];

export const pointedOf = ({ pointers }: AgentSession): Pointed => (pointers.length === 0 ? POINTED.none : POINTED.somewhere);
