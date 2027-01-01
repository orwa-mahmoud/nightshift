/** What runs on the whole computer and whom it belongs to. The UI and the server read the paths from here only. */
export const CONTROL_ROOM_PATHS = {
  /** GET the `ControlRoom`. */
  now: "/api/control-room",
  /** POST a `ControlStopRequest`: end one process, or an agent with all it started. Answers a `ControlStopped`. */
  stop: "/api/control-room/stop",
} as const;

/** Whom a process belongs to. Every process is in one group, and the four add up to the whole computer. */
export const CONTROL_GROUPS = { agent: "agent", started: "started", nightshift: "nightshift", other: "other" } as const;
export type ControlGroup = (typeof CONTROL_GROUPS)[keyof typeof CONTROL_GROUPS];

/** What an agent does in a conversation; `unknown` when the agent keeps nothing that says. */
export const AGENT_DOING = { working: "working", waiting: "waiting", idle: "idle", unknown: "unknown" } as const;
export type AgentDoing = (typeof AGENT_DOING)[keyof typeof AGENT_DOING];

/** Memory in bytes and processor cores in use. A figure that could not be read is null, never 0. */
export interface ControlShare {
  readonly memory: number | null;
  readonly processor: number | null;
}

/** The whole computer and its four groups. What is not one of the first three is in `other`. */
export interface ControlDial {
  /** In use now: bytes, or processor cores. */
  readonly used: number | null;
  readonly agent: number | null;
  readonly started: number | null;
  readonly nightshift: number | null;
  readonly other: number | null;
}

/** One process. Its number alone may be given to a later one, so it is named with when it started. */
export interface ControlProcess extends ControlShare {
  readonly pid: number;
  /** The process that started it, while that one runs. */
  readonly parent: number | null;
  /** What a person calls it. Its command line is never sent, since it may hold a secret. */
  readonly name: string;
  readonly group: ControlGroup;
  /** Epoch milliseconds; null when the system does not tell. */
  readonly startedAt: number | null;
}

/** A conversation a running agent holds, by the agent's own records. */
export interface ControlConversation {
  readonly id: string;
  readonly title: string | null;
  readonly folder: string | null;
  readonly projectId: string | null;
  readonly model: string | null;
  readonly doing: AgentDoing;
  /** Since when it does that, epoch milliseconds. */
  readonly since: number | null;
}

/** The work of a shift an agent holds. */
export interface ControlShift {
  readonly projectId: string;
  readonly shiftId: string;
  /** The record of this agent's own work, by which it alone is stopped; the shift itself for its Coordinator. */
  readonly ownId: string;
  readonly title: string;
  /** One of `AGENT_ROLES`. */
  readonly role: string;
  readonly item: { readonly id: string; readonly title: string } | null;
}

/** One running agent with everything below it. */
export interface ControlAgent extends ControlShare {
  /** The process it began with. */
  readonly pid: number;
  readonly startedAt: number | null;
  /** One of the hosts, such as `claude`, and its name as a person reads it. */
  readonly host: string;
  readonly hostTitle: string;
  /** It is an application with a window of its own, which may hold several conversations. */
  readonly isApplication: boolean;
  /** The agent that started it, while that one runs. */
  readonly startedBy: number | null;
  readonly doing: AgentDoing;
  readonly since: number | null;
  readonly folder: string | null;
  readonly project: { readonly id: string; readonly name: string } | null;
  readonly shift: ControlShift | null;
  readonly conversations: readonly ControlConversation[];
  readonly processes: readonly ControlProcess[];
  /** Its figures of the last minutes, oldest first. */
  readonly line: readonly (ControlShare & { readonly at: number })[];
}

/** A program no agent started, all its processes together. */
export interface ControlProgram extends ControlShare {
  readonly name: string;
  readonly processes: number;
  /** Who started it can be told. */
  readonly isKnown: boolean;
}

/** One minute of the last hour. */
export interface ControlPoint {
  readonly at: number;
  readonly memory: ControlDial;
  readonly processor: ControlDial;
}

/** The answer of `CONTROL_ROOM_PATHS.now`. */
export interface ControlRoom {
  readonly at: number;
  readonly computer: { readonly memory: number | null; readonly cores: number | null };
  readonly memory: ControlDial;
  /** Null figures until a second look: processor use is what was worked between two. */
  readonly processor: ControlDial;
  /** The disk the home folder is on, in bytes. */
  readonly disk: { readonly total: number; readonly free: number } | null;
  readonly agents: readonly ControlAgent[];
  /** What an agent started that still runs though the agent ended, or nothing says which agent it was. */
  readonly left: readonly (ControlProcess & { readonly isLeft: boolean })[];
  readonly nightshift: readonly ControlProcess[];
  /** The largest of everything else by memory or processor use. */
  readonly others: readonly ControlProgram[];
  /** The last hour, a point a minute, oldest first; only while a screen was open. */
  readonly line: readonly ControlPoint[];
  /** True when the system does not list its processes, so nothing of them is told. */
  readonly unlisted: boolean;
}

/** What to end. Each process it takes is asked to close. */
export interface ControlStopRequest {
  readonly pid: number;
  /** When it started, as it was told: a later program may have been given its number, and that one is left alone. */
  readonly startedAt: number | null;
  /** The process begins an agent, and everything of that agent ends with it. Otherwise it ends with what is below it. */
  readonly whole?: boolean;
  /** End it at once instead of asking it to close. */
  readonly force?: boolean;
}

/**
 * How that went. `running`: it was asked to close and did not. `gone`: it had ended, or its number belongs to another
 * program now, and nothing was ended. `notAgents`: no agent started it. `onShift`: it works on a shift and is stopped
 * through that.
 */
export const CONTROL_STOP_OUTCOMES = { ended: "ended", running: "running", gone: "gone", notAgents: "notAgents", onShift: "onShift" } as const;
export type ControlStopOutcome = (typeof CONTROL_STOP_OUTCOMES)[keyof typeof CONTROL_STOP_OUTCOMES];

export interface ControlStopped {
  readonly outcome: ControlStopOutcome;
  /** The processes that still run. */
  readonly left: readonly number[];
}
