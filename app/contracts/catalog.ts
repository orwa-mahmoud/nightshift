import type { OnBehalf } from "./delegation.js";

/**
 * The action catalog: everything a person can do in the app, as actions an agent can list,
 * describe and call. The screens' own buttons call the same actions, so an agent can do exactly
 * what a person can and nothing more.
 */

/** How an action changes things, which decides whether the person is asked first. */
export const ACTION_KINDS = {
  /** Reads only. */
  read: "read",
  /** Moves the screen: a page, a list's view. */
  navigate: "navigate",
  /** Changes only what the app keeps for the person, such as the theme, the dock or a suggestion shown to them. */
  preference: "preference",
  /** Changes a project's records. */
  write: "write",
  /** Changes records in a way that cannot simply be undone. */
  destructive: "destructive",
} as const;
export type ActionKind = (typeof ACTION_KINDS)[keyof typeof ACTION_KINDS];

/** The argument shapes an action can take: a flat object of named fields. */
export type ArgumentField =
  | { readonly type: "string"; readonly enum?: readonly string[]; readonly description: string }
  | { readonly type: "number"; readonly minimum?: number; readonly maximum?: number; readonly description: string }
  | { readonly type: "boolean"; readonly description: string };

export interface ArgumentSchema {
  readonly type: "object";
  readonly properties: Readonly<Record<string, ArgumentField>>;
  readonly required: readonly string[];
  readonly additionalProperties: false;
}

export interface ActionDescriptor {
  readonly key: string;
  /** One sentence in English for agents; people see the screen's own words. */
  readonly description: string;
  readonly kind: ActionKind;
  readonly arguments: ArgumentSchema;
  /** The argument naming the project the action acts on; a project session binds it to its own project. */
  readonly projectArgument?: string;
  /**
   * The records an action of the open screen acts on that its arguments do not name, such as the open
   * shift by `projectId` and `shiftId`, so the person who is asked about a call sees what it is about.
   */
  readonly on?: Readonly<Record<string, string>>;
  /**
   * A full JSON schema for actions whose arguments nest, such as a table's filters. Its owner checks
   * such arguments itself, so the catalog passes them through.
   */
  readonly jsonSchema?: unknown;
}

/** A short entry in the catalog list; `describe` gives the full descriptor. */
export interface CatalogEntry {
  readonly key: string;
  readonly kind: ActionKind;
  readonly description: string;
}

export interface ActionCall {
  readonly key: string;
  readonly args: Readonly<Record<string, unknown>>;
  /** The revision the call was planned against; a call against an older one is refused. */
  readonly expectedRevision?: number;
  /** The caller's own replay id: the same key twice runs once. */
  readonly idempotencyKey: string;
  /**
   * The person made this call with their own click, so it needs no approval. Only the screen sets
   * it; the doors for agents build their calls without it.
   */
  readonly byPerson?: boolean;
}

export const RECEIPT_STATUSES = {
  executed: "executed",
  awaitingApproval: "awaiting-approval",
  rejected: "rejected",
  stale: "stale",
  failed: "failed",
} as const;
export type ReceiptStatus = (typeof RECEIPT_STATUSES)[keyof typeof RECEIPT_STATUSES];

/** Why a call did not run, as a code; the screen and the agent each word it themselves. */
export const RECEIPT_REASONS = {
  unknownAction: "unknown-action",
  invalidArguments: "invalid-arguments",
  staleRevision: "stale-revision",
  declinedByPerson: "declined-by-person",
  notAvailable: "not-available",
  error: "error",
} as const;
export type ReceiptReason = (typeof RECEIPT_REASONS)[keyof typeof RECEIPT_REASONS];

/** Where the app is now, so a refused or finished call can say so. */
export interface AppState {
  readonly revision: number;
  readonly path: string;
  readonly theme: string | null;
  readonly language: string | null;
  readonly dock: { readonly side: string; readonly visibility: string } | null;
}

export interface Receipt {
  readonly key: string;
  readonly idempotencyKey: string;
  readonly status: ReceiptStatus;
  readonly reason?: ReceiptReason;
  /** For invalid arguments, which field and why. */
  readonly detail?: string;
  /** For a call the app's server refused, the server's error code. */
  readonly code?: string;
  /** The server's own reason for that refusal, in words a person reads. */
  readonly said?: string;
  readonly state: AppState;
  readonly result?: unknown;
  /** For a change an agent made, who let it run. */
  readonly allowedBy?: AllowedBy;
}

/** Which kinds the person is asked about before they run. */
export const APPROVAL_POLICIES = { writes: "writes", destructive: "destructive", never: "never" } as const;
export type ApprovalPolicy = (typeof APPROVAL_POLICIES)[keyof typeof APPROVAL_POLICIES];

/** The actions that start or stop a shift: asked about each on its own, and as what cannot be undone. */
export const SHIFT_ACTIONS = ["assistant.shift.start", "assistant.shift.stop", "plan.start", "shift.stop", "shift.resume", "schedule.run", "board.dispatch"] as const;

/** Whether an action's change cannot simply be undone: it says so, or it starts or stops a shift. */
export const isLasting = (action: Pick<ActionDescriptor, "key" | "kind">): boolean => action.kind === ACTION_KINDS.destructive || (action.kind === ACTION_KINDS.write && (SHIFT_ACTIONS as readonly string[]).includes(action.key));

export const needsApproval = (action: Pick<ActionDescriptor, "key" | "kind">, policy: ApprovalPolicy): boolean => {
  if (policy === APPROVAL_POLICIES.never) return false;
  return isLasting(action) || (policy === APPROVAL_POLICIES.writes && action.kind === ACTION_KINDS.write);
};

/** How a held call waits: for the person's approval, or as a draft the person sends themselves. */
export const APPROVAL_MODES = { approve: "approve", draft: "draft" } as const;
export type ApprovalMode = (typeof APPROVAL_MODES)[keyof typeof APPROVAL_MODES];

/** What came of a change the person was asked about: `covered` is one a wider yes let go ahead, `withdrawn` one its conversation was stopped before they answered. */
export const ASK_ANSWERS = { once: "once", conversation: "conversation", always: "always", covered: "covered", declined: "declined", withdrawn: "withdrawn" } as const;
export type AskAnswer = (typeof ASK_ANSWERS)[keyof typeof ASK_ANSWERS];
/** The answers the person gives a held call. */
export type GivenAnswer = Exclude<AskAnswer, "covered" | "withdrawn">;

/** What a held call acts on, by the names a person knows. */
export interface AskAbout {
  readonly projectId: string | null;
  /** The titles of the records its arguments name. */
  readonly records: readonly string[];
  /** The one name that says what it is about in a line; null when nothing in it has one. */
  readonly subject: string | null;
}

/** How the screen that ran a call holds it for the person. */
export interface HeldAs {
  readonly descriptor: ActionDescriptor;
  readonly mode: ApprovalMode;
  readonly about: AskAbout;
}

/** An agent's call the person is asked about before it runs. */
export interface HeldCall extends HeldAs {
  readonly callId: string;
  readonly call: ActionCall;
  /** The conversation whose agent made the call; null for an agent outside the app. */
  readonly sessionId: string | null;
  /** The project that conversation belongs to. */
  readonly projectId: string | null;
  readonly onBehalf: OnBehalf | null;
  readonly at: string;
}

export interface HeldCallsResponse {
  readonly asks: readonly HeldCall[];
  /** The conversations whose agent waits for the person on a permission or a question of its own. */
  readonly sessions: readonly string[];
}

/** Who let an agent's change run: the person when asked, a delegation of theirs, or their setting. */
export const ALLOWED_BY = { person: "person", delegation: "delegation", setting: "setting" } as const;
export type AllowedBy = (typeof ALLOWED_BY)[keyof typeof ALLOWED_BY];

type FieldOf<T extends ArgumentField["type"]> = Extract<ArgumentField, { type: T }>;

const checkText = (name: string, field: FieldOf<"string">, value: unknown): string | undefined => {
  if (typeof value !== "string") return `${name} must be text`;
  if (field.enum !== undefined && !field.enum.includes(value)) return `${name} must be one of ${field.enum.join(", ")}`;
  return undefined;
};

const checkNumber = (name: string, field: FieldOf<"number">, value: unknown): string | undefined => {
  if (typeof value !== "number" || !Number.isFinite(value)) return `${name} must be a number`;
  if (field.minimum !== undefined && value < field.minimum) return `${name} must be at least ${String(field.minimum)}`;
  if (field.maximum !== undefined && value > field.maximum) return `${name} must be at most ${String(field.maximum)}`;
  return undefined;
};

/** What is wrong with one argument's value for its field, or undefined when it fits. */
const checkValue = (name: string, field: ArgumentField, value: unknown): string | undefined => {
  if (field.type === "string") return checkText(name, field, value);
  if (field.type === "number") return checkNumber(name, field, value);
  return typeof value === "boolean" ? undefined : `${name} must be true or false`;
};

/** Checks arguments against an action's schema; returns what is wrong, or undefined when they fit. */
export const checkArguments = (schema: ArgumentSchema, args: Readonly<Record<string, unknown>>): string | undefined => {
  for (const name of schema.required) if (!(name in args)) return `${name} is required`;
  for (const [name, value] of Object.entries(args)) {
    const field = schema.properties[name];
    if (field === undefined) return `${name} is not an argument of this action`;
    const problem = checkValue(name, field, value);
    if (problem !== undefined) return problem;
  }
  return undefined;
};

export const NO_ARGUMENTS: ArgumentSchema = { type: "object", properties: {}, required: [], additionalProperties: false };

/** Agents see a catalog key as a tool name; tool names cannot hold dots, so `dock.move` is `dock_move`. */
/** The three MCP tools every door onto the catalog offers; they stay the same while the screen changes. */
export const CATALOG_TOOLS = { catalog: "catalog", describe: "describe", execute: "execute" } as const;

/** The keys of actions that go by another name now, so a call that still uses one is told the key to use. */
export const REPLACED_ACTIONS = {
  "assistant.run.start": "assistant.shift.start",
  "assistant.run.stop": "assistant.shift.stop",
  "assistant.run.show": "assistant.shift.show",
  "assistant.run.progress": "assistant.shift.progress",
  "assistant.run.report": "assistant.shift.report",
  "run.open": "shift.open",
  "run.stop": "shift.stop",
  "run.message": "shift.message",
  "run.receipt": "shift.receipt",
  "run.diff": "shift.diff",
  "run.floor": "shift.floor",
  "run.extend": "shift.extend",
  "run.rule": "shift.rule",
  "run.change.answer": "shift.change.answer",
  "plan.set-run": "plan.set-shift",
  "workers.set": "agents.set",
} as const;

/** The tools a conversation's agent answers from: the projects' own records, read by the server with or without a screen, and the way to a place they name. */
export const LOOK_UP_TOOLS = { overview: "overview", shifts: "shifts", decisions: "decisions", drafts: "drafts", findings: "findings", find: "find", read: "read", projectCommands: "project_commands", takeThere: "take_there" } as const;

/** The tools among them that go by another name now. */
export const REPLACED_TOOLS = { runs: "shifts" } as const;

export const toolNameOf = (key: string): string => key.replaceAll(".", "_");

/**
 * Where an agent on this computer, outside the browser, lists, describes and calls the catalog.
 * The app's key guards it, unlike a chat session's own endpoint.
 */
export const CATALOG_MCP_PATH = "/api/catalog/mcp";
