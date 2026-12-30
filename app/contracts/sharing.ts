/**
 * What a project shares through Git and what stays in the person's own room. Every answer is read
 * from `ns share`, `ns room` and `ns conversation`; the app changes sharing only through them.
 * Nothing here stages, untracks, commits, publishes or changes a remote: Git is the person's.
 */

export const SHARING_PATHS = {
  /** GET: the project's sharing as it stands. */
  sharing: "/api/projects/:projectId/sharing",
  /** POST a `SharingChange`: its preview, or with `apply` the managed ignore block rewritten; answers a `SharingChangeAnswer`. An apply needs the person's own click (`PERSON_CLICK_HEADER`). */
  change: "/api/projects/:projectId/sharing/change",
  /** POST a `Cleaning`: the records it names written without what names this computer, and without a password, key or token; answers a `CleaningAnswer`. Needs the person's own click. */
  clean: "/api/projects/:projectId/sharing/clean",
  /** GET: how to open the conversation a shared record names by its label; answers a `ConversationWays`. */
  conversation: "/api/projects/:projectId/conversations/:label",
  /** GET: where the person's room is, and whether it keeps its own history. */
  room: "/api/projects/:projectId/room",
  /** POST a `PromoteRequest`: its preview, or with `apply` the record copied into the shared tree; answers a `PromoteAnswer`. An apply needs the person's own click. */
  promote: "/api/projects/:projectId/room/promote",
  /** POST: make the room its own Git repository, local only; answers the `Room`. Needs the person's own click. */
  roomHistory: "/api/projects/:projectId/room/history",
  /** POST a `TakeOutRequest`: starts the conversation that takes the named files out of Git; answers a `TakeOutStarted`. */
  takeOut: "/api/projects/:projectId/sharing/take-out",
} as const;

/** The kinds of Nightshift records a project may share, in the order they are offered. */
export const SHARING_CATEGORIES = ["plans", "decisions", "receipts", "evidence", "events", "catalogs", "rules"] as const;
export type SharingCategory = (typeof SHARING_CATEGORIES)[number];

/** Where a category or path lives: in the shared tree, or in the person's room. */
export const SHARING_CHOICES = { shared: "shared", personal: "personal" } as const;
export type SharingChoice = (typeof SHARING_CHOICES)[keyof typeof SHARING_CHOICES];

/** What a change sets a path to so it follows its category again; never a category's own choice. */
export const FOLLOW_CATEGORY = "category";
export type SharingSetChoice = SharingChoice | typeof FOLLOW_CATEGORY;

/** What Git holds for a path now. */
export const GIT_STATES = { tracked: "tracked", ignored: "ignored", untracked: "untracked", absent: "absent" } as const;
export type GitState = (typeof GIT_STATES)[keyof typeof GIT_STATES];

/** Why a path should not leave the person's machine. */
export const SENSITIVE_KINDS = ["secret", "private-key", "environment", "session", "runtime", "database"] as const;
export type SensitiveKind = (typeof SENSITIVE_KINDS)[number];

/** One path a category covers, as it is on disk and in Git. */
export interface SharingPath {
  readonly path: string;
  /** The layout key it is. */
  readonly key: string;
  readonly choice: SharingChoice;
  readonly git: GitState;
  /** The path is named on its own, apart from its category's choice. */
  readonly ownChoice: boolean;
}

/** A link in a shared record that others cannot follow: it points at a personal, missing or outside path. */
export interface UnfollowableLink {
  /** The shared record that holds the link. */
  readonly from: string;
  readonly to: string;
  readonly why: "personal" | "missing" | "outside";
}

/** A path that would be shared and should not be. */
export interface SensitivePath {
  readonly path: string;
  readonly kind: SensitiveKind;
}

/** Why a record is never written again: Nightshift reads it as settings, people signed lines of it, or a shift's totals are counted from it. */
export const FIXED_RECORDS = ["settings", "signed", "raw"] as const;
export type FixedRecord = (typeof FIXED_RECORDS)[number];

/** A record that names this computer: by a path of it, or by the id of a conversation it ran. */
export interface NamingRecord {
  readonly path: string;
  readonly paths: boolean;
  /** How many conversations it names by their ids. */
  readonly conversations: number;
  /** Why it is not one to clean; null for one that is. */
  readonly fixed: FixedRecord | null;
}

/** The kinds of password, key or token a shared record may seem to hold. */
export const SECRET_KINDS = ["password", "key", "token", "header", "url", "pattern", "random"] as const;
export type SecretKind = (typeof SECRET_KINDS)[number];

/** One find in a shared record: its kind and line, never the value. */
export interface SecretFind {
  readonly kind: SecretKind;
  readonly line: number;
}

/** A shared record whose text seems to hold a password, key or token. */
export interface SecretRecord {
  readonly path: string;
  readonly finds: readonly SecretFind[];
  /** Why it is not one to clean; null for one that is. */
  readonly fixed: FixedRecord | null;
}

/** One category's choice and the paths it covers. */
export interface SharingCategoryState {
  readonly category: SharingCategory;
  readonly choice: SharingChoice;
  readonly paths: readonly SharingPath[];
}

/** A shared rule, plan or catalog that others wrote or changed since the person's last start here; the next start that follows it names it. */
export interface PulledChange {
  readonly path: string;
  readonly category: SharingCategory;
  /** The content's revision now, and at the person's last start; null when no start knew it. */
  readonly revision: string;
  readonly before: string | null;
}

/** The project's sharing as it stands. */
export interface SharingState {
  /** Nothing shared beyond the shipped defaults, and no remote is needed. */
  readonly solo: boolean;
  /** The Git repository the project's records are seen by; null when the project is in none. */
  readonly repository: string | null;
  readonly categories: readonly SharingCategoryState[];
  readonly unfollowable: readonly UnfollowableLink[];
  /** Pages Nightshift draws whose every link resolves in the shared tree, so others can rebuild them from what is shared. */
  readonly reconstructable: readonly string[];
  /** Files and folders the person put in the records folder that Git shares, of every kind. */
  readonly own?: readonly string[];
  readonly sensitive: readonly SensitivePath[];
  /** Shared records that name this computer. */
  readonly naming: readonly NamingRecord[];
  /** Shared records whose text seems to hold a password, key or token. */
  readonly secrets: readonly SecretRecord[];
  /** Why the project's own patterns for passwords and keys are not in use, when one of them cannot be read; null when all are. */
  readonly secretProblem?: string | null;
  readonly pulled: readonly PulledChange[];
}

/** A change of sharing, by category or by path; previewed unless `apply`. */
export interface SharingChange {
  /** Each target is a `SharingCategory` or a path inside the records folder. */
  readonly set: readonly { readonly target: string; readonly choice: SharingSetChoice }[];
  readonly apply: boolean;
  /** The person said no to signing after Share through Git. Kept, and signing is not offered again. */
  readonly declineSigning?: boolean;
}

/** What a change would do, or did. */
export interface SharingChangeAnswer {
  /** Nightshift's own block of the records folder's `.gitignore` before and after; the person's lines are kept. */
  readonly managedBefore: readonly string[];
  readonly managedAfter: readonly string[];
  /** Paths the change newly shares, and newly keeps personal. */
  readonly sharing: readonly string[];
  readonly keeping: readonly string[];
  /** Paths already tracked that the change would ignore: Git keeps their earlier copies in history. */
  readonly stillTracked: readonly string[];
  /** After an apply, tracked paths the index now holds that the change did not choose to share. */
  readonly unexpected: readonly string[];
  /** Paths the change names shared that Git still ignores: a rule outside Nightshift's block keeps them out. */
  readonly unshareable: readonly string[];
  /** The person's own line that leaves the whole records folder out of Git, and the file that holds it; null when no line does that to a path above. */
  readonly leftOutBy: { readonly file: string; readonly line: string } | null;
  readonly sensitive: readonly SensitivePath[];
  /** Records the change would share, or shared, that name this computer. */
  readonly naming: readonly NamingRecord[];
  /** Records the change would share, or shared, whose text seems to hold a password, key or token. */
  readonly secrets: readonly SecretRecord[];
  readonly applied: boolean;
  /** After the first apply that newly shares, while signing is off and the offer has not been made: ask once whether to sign what the person does. */
  readonly offerSigning?: boolean;
}

/** The records to clean, shared or still personal: files, or folders for all they hold. */
export interface Cleaning {
  readonly paths: readonly string[];
}

/** What cleaning did: the records written again, and those of a named folder left as they are. */
export interface CleaningAnswer {
  readonly cleaning: readonly NamingRecord[];
  readonly left: readonly NamingRecord[];
  /** Records written again, or to write, whose text seemed to hold a password, key or token. */
  readonly secrets: readonly SecretRecord[];
  /** Those of a named folder left as they are, because they are not written again. */
  readonly leftSecrets: readonly SecretRecord[];
  readonly applied: boolean;
}

/** How to open a conversation from its label: its agent's ways, or every agent's when no record says whose it is. None when this computer does not know it. */
export interface ConversationWays {
  readonly label: string;
  readonly agents: readonly {
    readonly host: string;
    readonly title: string;
    /** A command for a terminal, then links. */
    readonly ways: readonly string[];
  }[];
}

/** The person's room: outside the repository, optionally its own Git history. */
export interface Room {
  readonly path: string;
  readonly history: boolean;
  /** Personal layout keys moved by the room's own layout file; `refused` says why one is not moved. */
  readonly overrides: readonly { readonly key: string; readonly path: string; readonly refused: string | null }[];
  /** The records kept in it, each by its path inside the room; any of them can be copied into the project. */
  readonly records: readonly string[];
}

export interface PromoteRequest {
  readonly path: string;
  readonly apply: boolean;
}

/** What promoting a personal record would copy into the shared tree, or did. */
export interface PromoteAnswer {
  readonly from: string;
  readonly to: string;
  /** Personal records it links to, which others could not follow unless promoted too. */
  readonly dependencies: readonly string[];
  readonly sensitive: readonly SensitivePath[];
  readonly applied: boolean;
}

/** The files to take out of Git, and the agent that does it with the person. */
export interface TakeOutRequest {
  readonly files: readonly string[];
  readonly host: string;
  readonly connection?: string | null;
  readonly model?: string | null;
  readonly effort?: string | null;
  readonly title?: string;
  /** The repository that holds the files, when it is not the one that holds the records. */
  readonly repository?: string;
}

/** The conversation started for a `TakeOutRequest`. The person sees it and can write in it. */
export interface TakeOutStarted {
  readonly sessionId: string;
}
