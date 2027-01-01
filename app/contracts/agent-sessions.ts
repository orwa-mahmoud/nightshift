import type { ChatEvent } from "./chat.js";
import type { ControlShift } from "./control-room.js";
import type { ProjectStorage } from "./health.js";

/** The sessions that every agent keeps on the computer, and the room Nightshift's own work takes beside them. */
export const AGENT_SESSION_PATHS = {
  /** GET an `AgentSessionsResponse`. What changed since the last look is measured, and nothing else. */
  all: "/api/control-room/sessions",
  /** POST a `ShowSessionRequest`: show the session in the system's file manager. */
  show: "/api/control-room/sessions/show",
  /** GET a `SessionSaidResponse` of the session `agent` and `id` name: the last of what was said, what was before the place `before`, or what came since the place `after`. */
  said: "/api/control-room/sessions/said",
  /** POST a `ShowSessionRequest`: open a session that has ended as a chat that goes on with it; answers an `OpenedSession`. */
  open: "/api/control-room/sessions/open",
  /** POST a `TakeOutSessionsRequest`: move the sessions to the system's Trash. Answers a `TakenOutSessions`. */
  trash: "/api/control-room/sessions/trash",
  /** GET a `NightshiftRoomResponse` as it was last measured; POST: measure again what is out of date. */
  nightshift: "/api/control-room/sessions/nightshift",
} as const;

/**
 * How what an agent keeps stands. `none`: it is installed and nothing was found where it keeps sessions.
 * `changed`: what is there is in no known shape, as after an update. `inPart`: some of it could not be read.
 */
export const SESSION_AGENT_STATES = { read: "read", none: "none", notInstalled: "notInstalled", changed: "changed", inPart: "inPart", failed: "failed" } as const;
export type SessionAgentState = (typeof SESSION_AGENT_STATES)[keyof typeof SESSION_AGENT_STATES];

/**
 * Why a session cannot be taken out. `unsure`: whether it runs cannot be told, and its agent does. `shift`: a shift
 * that is not over names it. `shared`: it is kept in files that other sessions share. `continued`: another session
 * goes on from it. `untold`: another one may, and its record does not say from which.
 */
export const SESSION_STAYS = { running: "running", unsure: "unsure", shift: "shift", shared: "shared", continued: "continued", untold: "untold" } as const;
export type SessionStays = (typeof SESSION_STAYS)[keyof typeof SESSION_STAYS];

/** Why a session was not moved though that was asked. `noTrash`: the system has none for it, and nobody agreed to delete it for good. `inPart`: a part of it went and could not be put back. */
export const SESSION_KEPT = { gone: "gone", noTrash: "noTrash", failed: "failed", inPart: "inPart" } as const;
export type SessionKept = (typeof SESSION_KEPT)[keyof typeof SESSION_KEPT];

/** What of Nightshift can point to a session: a shift it worked, or a decision that names it. */
export const SESSION_POINTERS = { shift: "shift", decision: "decision" } as const;
export type SessionPointerKind = (typeof SESSION_POINTERS)[keyof typeof SESSION_POINTERS];

export interface SessionPointer {
  readonly kind: SessionPointerKind;
  readonly projectId: string;
  readonly id: string;
  readonly title: string;
}

/** The project a session worked in. */
export interface SessionProject {
  /** Its id on the list of projects; null when it is not on it. */
  readonly id: string | null;
  readonly name: string;
  readonly path: string;
  /** Its folder is not on the disk any more. */
  readonly gone: boolean;
  /** Its folder is in the system's temporary folder. */
  readonly temporary: boolean;
}

export interface AgentSession {
  /** The agent's key, as its host goes by. */
  readonly agent: string;
  readonly id: string;
  /** Its title, else the first words of the person; null when its records say neither. */
  readonly title: string | null;
  /** The folder it worked in; null when its records do not say. */
  readonly folder: string | null;
  readonly project: SessionProject | null;
  /** The room it takes with everything that is its own; null when it shares its files with other sessions, or they could not be read. */
  readonly bytes: number | null;
  /** When it was last used, epoch milliseconds; null when that is not known. */
  readonly usedAt: number | null;
  /** Whether a process works it now; null where that cannot be told. */
  readonly running: boolean | null;
  readonly pointers: readonly SessionPointer[];
  /** Why it cannot be taken out now; null when it can. */
  readonly stays: SessionStays | null;
}

/** Files in which an agent keeps many sessions together, so the room of one cannot be told. */
export interface SessionStore {
  readonly path: string;
  readonly bytes: number;
  /** How many of the listed sessions are in it alone. */
  readonly sessions: number;
}

export interface SessionAgent {
  readonly agent: string;
  readonly state: SessionAgentState;
  /** What its sessions and the files they share take together. */
  readonly bytes: number;
  readonly sessions: number;
  readonly stores: readonly SessionStore[];
  /** How many things among its sessions are in no known shape. */
  readonly unknown: number;
  /** Whether the system has a Trash for what it keeps. */
  readonly trash: boolean;
}

export interface AgentSessionsResponse {
  readonly agents: readonly SessionAgent[];
  readonly sessions: readonly AgentSession[];
  /** How many sessions and shared files were measured for this answer; the others stood as they were. */
  readonly measured: number;
  /** When this was looked at, epoch milliseconds. */
  readonly at: number;
}

export interface ShowSessionRequest {
  readonly agent: string;
  readonly id: string;
}

/**
 * Where a session stands. `chat`: the app holds it. `shift`: it works on a shift. `elsewhere`: another program
 * has it open. `ended`: no program has. `unknown`: that cannot be told.
 */
export const SESSION_STANDINGS = { chat: "chat", shift: "shift", elsewhere: "elsewhere", ended: "ended", unknown: "unknown" } as const;

export type SessionStanding =
  | { readonly kind: typeof SESSION_STANDINGS.chat; readonly sessionId: string }
  | { readonly kind: typeof SESSION_STANDINGS.shift; readonly shift: ControlShift }
  /** `program`: what has it open, by the name a person knows; null when only the system told that something has. */
  | { readonly kind: typeof SESSION_STANDINGS.elsewhere; readonly program: string | null; readonly isApplication: boolean }
  /** `opens`: its agent can take it up again. `folderGone`: the folder it worked in is not there any more. */
  | { readonly kind: typeof SESSION_STANDINGS.ended; readonly opens: boolean; readonly folderGone: boolean }
  | { readonly kind: typeof SESSION_STANDINGS.unknown };

/** One thing said, with when; an empty time where the agent keeps none. */
export interface SaidEvent {
  readonly at: string;
  readonly event: ChatEvent;
}

export interface SaidPart {
  /** What was said, the first first. */
  readonly events: readonly SaidEvent[];
  /** The place where the part before this one ends; null when this is the beginning. */
  readonly before: string | null;
  /** The place where what comes next begins; null for a record that does not grow. */
  readonly end: string | null;
  /** It does not go on from the place asked for, and takes the place of everything read before. */
  readonly afresh: boolean;
}

export interface SessionSaidResponse {
  readonly title: string | null;
  readonly folder: string | null;
  readonly project: SessionProject | null;
  readonly standing: SessionStanding;
  /** Null when what was said cannot be read. */
  readonly part: SaidPart | null;
}

export interface OpenedSession {
  readonly sessionId: string;
}

export interface TakeOutSessionsRequest {
  readonly sessions: readonly ShowSessionRequest[];
  /** The person agreed that what has no Trash is deleted for good. */
  readonly forGood: boolean;
}

/** What came of every session that was to go. */
export interface TakenOutSessions {
  readonly moved: readonly { readonly agent: string; readonly id: string; readonly title: string | null; readonly bytes: number }[];
  readonly kept: readonly { readonly agent: string; readonly id: string; readonly title: string | null; readonly why: SessionStays | SessionKept }[];
}

/** The room Nightshift's own work takes in each project: its records, worktrees and build output. */
export interface NightshiftRoomResponse {
  readonly projects: readonly { readonly projectId: string; readonly name: string; readonly storage: ProjectStorage }[];
}
