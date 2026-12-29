/**
 * What an agent is given besides the person's messages: the instruction files it reads, the memories
 * it saved, its skills, and what Nightshift adds. What a conversation's own record names was really
 * given; for an agent that keeps no such record the list is worked out from the files it reads.
 */

export const TOLD_KINDS = { instructions: "instructions", memory: "memory", skill: "skill", nightshift: "nightshift" } as const;
export type ToldKind = (typeof TOLD_KINDS)[keyof typeof TOLD_KINDS];

/** Whose an entry is; `agent` is the agent's maker. */
export const TOLD_OWNERS = { person: "person", project: "project", company: "company", plugin: "plugin", agent: "agent", nightshift: "nightshift" } as const;
export type ToldOwner = (typeof TOLD_OWNERS)[keyof typeof TOLD_OWNERS];

/**
 * How much of an entry the agent has: its `whole` text, only its `start`, only what it is `named` and
 * is for, or nothing: because it comes `later`, once the agent works on the files it is for, or because
 * it went `unread` although the file is there. `expected` is a file the agent reads without a record
 * that says so.
 */
export const TOLD_STANDINGS = { whole: "whole", start: "start", named: "named", later: "later", unread: "unread", expected: "expected" } as const;
export type ToldStanding = (typeof TOLD_STANDINGS)[keyof typeof TOLD_STANDINGS];

/** Why an entry is not changed from here. */
export const TOLD_LOCKS = { plugin: "plugin", company: "company", agent: "agent", nightshift: "nightshift" } as const;
export type ToldLock = (typeof TOLD_LOCKS)[keyof typeof TOLD_LOCKS];

/**
 * What Nightshift adds: what the conversation is for and may do, the character it acts as, the shift's
 * agreement, the item in hand, and what Nightshift told it as it worked.
 */
export const TOLD_PARTS = { purpose: "purpose", character: "character", contract: "contract", item: "item", notices: "notices" } as const;
export type ToldPart = (typeof TOLD_PARTS)[keyof typeof TOLD_PARTS];

export interface ToldEntry {
  readonly kind: ToldKind;
  /** Which of Nightshift's own it is; null for anything else, which has a name. */
  readonly part: ToldPart | null;
  readonly owner: ToldOwner;
  readonly name: string;
  /** What it is for, in its own words; empty when it does not say. */
  readonly description: string;
  /** Its file; null for one that is in no file, whose words are in `text`. */
  readonly path: string | null;
  readonly text: string | null;
  readonly standing: ToldStanding;
  /** About how many tokens of it the agent holds; for one it was not given, how many it would take. */
  readonly tokens: number;
  /** Whether the file changed after the agent was given it. */
  readonly changed: boolean;
  readonly lock: ToldLock | null;
}

export interface ToldResponse {
  /** The agent; null for a shift nobody has worked yet. */
  readonly host: string | null;
  /** Whether the conversation's own record says what was given; false when the list is worked out from the files. */
  readonly reported: boolean;
  /** Whether the files this agent reads are known at all. */
  readonly known: boolean;
  readonly entries: readonly ToldEntry[];
}

/** A memory an agent saved by itself. */
export interface SavedMemory {
  readonly host: string;
  readonly path: string;
  readonly name: string;
  readonly description: string;
  /** The folder of the project it was saved in, or the agent's name for it when that folder is not known; null when it is for every project. */
  readonly project: string | null;
  readonly tokens: number;
  /** When its file was last written; null when that is not known. */
  readonly writtenAt: string | null;
  /** Whether it is the index each conversation is given, which leads to the others. */
  readonly index: boolean;
  readonly lock: ToldLock | null;
}

export interface MemoriesResponse {
  readonly memories: readonly SavedMemory[];
  /** What could not be read, and why. */
  readonly problems: readonly string[];
}

/** One file of the lists above. */
export interface ToldFile {
  readonly path: string;
  readonly text: string;
  /** The file it is a link to, which a change is written to; null for an ordinary file. */
  readonly linkTo: string | null;
  /** What deleting it removes: the file, or a skill's whole folder. */
  readonly removes: string;
  /** How many files go with it. */
  readonly files: number;
  /** The index that leads to it, whose line goes with it; null when none does. */
  readonly index: string | null;
  readonly lock: ToldLock | null;
}

/** A change to a file: its new text, and the text it was made from, so a change made meanwhile is never lost. */
export interface ToldFileChange {
  readonly path: string;
  readonly text: string;
  readonly was: string;
}

/** The query parameter that names a file. */
export const TOLD_FILE_PARAM = "path";

export const TOLD_PATHS = {
  /** GET a `ToldResponse`. */
  session: (sessionId: string) => `/api/told/sessions/${encodeURIComponent(sessionId)}`,
  /** GET a `ToldResponse`, for the conversation that works the shift. */
  shift: (projectId: string, shiftId: string) => `/api/told/projects/${encodeURIComponent(projectId)}/shifts/${encodeURIComponent(shiftId)}`,
  /** GET a `MemoriesResponse`. */
  memories: "/api/told/memories",
  /** GET or DELETE the file `TOLD_FILE_PARAM` names, PUT a `ToldFileChange`; only a file one of the lists gave. GET and PUT answer with a `ToldFile`. */
  file: "/api/told/file",
} as const;
