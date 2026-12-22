import type { ErrorBody } from "./api.js";

/**
 * Taking a project away together with everything Nightshift keeps for it. Taking it off the list alone is
 * `PROJECT_PATHS.remove`, which leaves every file where it is.
 */
export const REMOVAL_PATHS = {
  /** GET a `ProjectRemoval`: what deleting the project's Nightshift files takes and what stays. It changes nothing. */
  removal: "/api/projects/:projectId/removal",
  /** POST a `PurgeRequest`: delete the project's Nightshift files, then take it off the list. Only the person's own click does. Answers a `PurgeResponse`, or with 409 a `PurgeRefused`. */
  purge: "/api/projects/purge",
} as const;

/** Why a project has no Nightshift files that can be deleted from the app. */
export const REMOVAL_WHY_NOT = {
  /** The project's own folder is not there. */
  missing: "missing",
  /** It has no records yet. */
  notSetUp: "not-set-up",
  /** The folder chosen for its records is not there: it went already, or its disk is not connected. */
  recordsGone: "records-gone",
  /** Its link does not name one folder. */
  badLink: "bad-link",
  /** Its own link leads outside it, and the person has not accepted it. */
  linkWaits: "link-waits",
  /** Another project keeps its records in the folder too, or is in it itself: `usedBy` names each. */
  usedByOthers: "used-by-others",
  /** The folder chosen for its records holds something, and not Nightshift's records. */
  notRecords: "not-records",
  /** The folder is a link to another one, or holds more than records, such as the project itself or the person's home folder. */
  unsafe: "unsafe",
  /** An install one of its shifts began is not settled, and the record of how to undo it is in the folder. */
  installOpen: "install-open",
} as const;
export type RemovalWhyNot = (typeof REMOVAL_WHY_NOT)[keyof typeof REMOVAL_WHY_NOT];

/** How many of each kind of record the folder holds; null for a kind that could not be read, never 0. */
export interface RemovalCounts {
  /** The shifts that are not archived. */
  readonly shifts: number | null;
  /** The shifts that are archived. */
  readonly archived: number | null;
  /** The plans waiting to be started. */
  readonly plans: number | null;
  /** The drafts and ideas that wait. */
  readonly drafts: number | null;
  /** The decisions that wait for an answer. */
  readonly decisions: number | null;
  /** The receipts of every shift, archived ones too. */
  readonly receipts: number | null;
}

/** A shift at work: it is stopped first. */
export interface RemovalShift {
  /** The id its page goes by; empty for the one shift an early version kept. */
  readonly id: string;
  readonly title: string;
}

/** A worktree in the folder with work that is nowhere else: changes not committed, commits on no branch, or one that could not be looked into. A repository of its own in the folder is one until a remote has every commit of it. */
export interface UnsavedWork {
  /** Its branch; null when it is on none. */
  readonly branch: string | null;
  readonly path: string;
}

/** What deleting a project's Nightshift files takes, and what stays. */
export interface ProjectRemoval {
  /** The whole path of the folder that is deleted; null when there is none to delete, and `whyNot` says why. */
  readonly records: string | null;
  /** Null exactly while `records` names a folder. */
  readonly whyNot: RemovalWhyNot | null;
  /** The other projects that need the folder; empty but for `usedByOthers`. */
  readonly usedBy: readonly { readonly name: string; readonly path: string }[];
  /** The project's other folders on the list, such as a repository whose link names it: the same records are theirs, and they go off the list with it. */
  readonly folders: readonly string[];
  /** Git tracks files in the folder: they go on this computer only, and Git shows them as deleted until someone commits that or brings them back. */
  readonly shared: boolean;
  readonly counts: RemovalCounts;
  /** While it names one, nothing is deleted. */
  readonly atWork: readonly RemovalShift[];
  readonly unsaved: readonly UnsavedWork[];
  /** The folders that stay: every other one that holds records of the project, the worktrees of its shifts outside the folder, and the person's own room for it. */
  readonly kept: readonly string[];
}

export interface PurgeRequest {
  readonly projectId: string;
  /** The folder the person was shown, `ProjectRemoval.records`; any other is refused. */
  readonly records: string;
}

export interface PurgeResponse {
  /** The folder that was deleted, or was begun with. */
  readonly deleted: string;
  readonly kept: readonly string[];
  /** The whole path of each thing that could not be deleted. While it names one the project stays on the list, and the same request finishes it. */
  readonly left: readonly string[];
}

/** Why a purge was refused before anything was touched. */
export const PURGE_REFUSALS = {
  /** The folder is not the one the person was shown, or it cannot be deleted by now: `removal` says why. */
  changed: "changed",
  /** A shift is at work: `removal.atWork` names it. */
  atWork: "at-work",
  /** Another command writes these records now, or a watchman has not left yet: it can be done in a moment. */
  busy: "busy",
} as const;
export type PurgeRefusal = (typeof PURGE_REFUSALS)[keyof typeof PURGE_REFUSALS];

/** The 409 answer to a purge; nothing was touched. */
export interface PurgeRefused extends ErrorBody {
  readonly why: PurgeRefusal;
  /** What a purge would take now. */
  readonly removal: ProjectRemoval;
}
