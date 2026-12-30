/**
 * The catalogs: shifts, evidence, gates, edge cases, receipt templates, plan items, plan contracts,
 * morning reports, profiles, priorities and tags, each a tree of Markdown entries. Every project reads the
 * shipped entries and the person's own; a project may add its team's, kept in its repository. The
 * app reads them here and changes them only through `ns catalog`.
 */

export const CATALOGS_PATHS = {
  /** GET: every catalog as its tree, with the project's team entries. */
  catalogs: "/api/projects/:projectId/catalogs",
  /** GET `?key=`: one entry's text and fields. */
  entry: "/api/projects/:projectId/catalogs/:catalog/entry",
  /** POST a `CatalogChange`. */
  changes: "/api/projects/:projectId/catalogs/:catalog/changes",
  /** GET: what the project's own settings add to one catalog, a `CatalogFoldersResponse`. */
  folders: "/api/projects/:projectId/catalogs/:catalog/folders",
  /** GET: what the person adds to one catalog in every project, a `CatalogFoldersResponse`. POST a `CatalogFoldersChange`: sets it, and answers the same. */
  commonFolders: "/api/catalogs/:catalog/folders",
  /** GET: what projects keep that one set for every project makes unneeded, a `CatalogCopiesResponse`. POST a `CatalogCopiesChoice`: takes it out of them, and answers the same. */
  copies: "/api/catalogs/copies",
  /** GET: the catalogs every project reads, shipped and the person's own. */
  common: "/api/catalogs",
  /** GET `?key=`: one entry of the catalogs every project reads. */
  commonEntry: "/api/catalogs/:catalog/entry",
  /** POST a `CatalogChange` to the person's own catalog. */
  commonChanges: "/api/catalogs/:catalog/changes",
  /** GET: every project with the profile its rules choose, a `ProfileUsesResponse`. */
  profileUses: "/api/profiles/uses",
  /** POST a `ProfileChoice`: the profile the project's rules choose (`plan.profile`). */
  projectProfile: "/api/projects/:projectId/profile",
  /** GET `?key=`: what the project's teammates lack of a profile, a `ProfileReach`. POST a `ProfileCopy`: copies that to the project, and answers the same. */
  profileReach: "/api/projects/:projectId/profile/reach",
  /** GET `?key=`: what applying that profile would change in this project's waiting plans, running shifts and paused shifts, a `ProfileReview`. POST `?key=` a `ProfileApply`: writes it where the owner ticked, and answers the review as it now stands. */
  profileReview: "/api/projects/:projectId/profile/review",
  /** GET `?key=`: the same review across every project the person keeps, for a profile saved for all of them. POST `?key=` a `ProfileApply`. */
  commonProfileReview: "/api/catalogs/profiles/review",
} as const;

/** The query parameter that names an entry. */
export const CATALOG_KEY_PARAM = "key" as const;

/** Where an entry or a folder comes from. `folder` is one the person named for every project, or one the project's rules name. */
export const CATALOG_SOURCES = {
  shipped: "shipped",
  team: "team",
  person: "person",
  folder: "folder",
} as const;
export type CatalogSource = (typeof CATALOG_SOURCES)[keyof typeof CATALOG_SOURCES];

/** Whose folder a change writes: the team's, in the project, or the person's own. */
export const CATALOG_SCOPES = { team: "team", person: "me" } as const;
export type CatalogScope = (typeof CATALOG_SCOPES)[keyof typeof CATALOG_SCOPES];

/** The changes `ns catalog` makes, by its own action words. */
export const CATALOG_ACTIONS = {
  folder: "folder",
  move: "move",
  copy: "copy",
  create: "new",
  save: "save",
  hide: "hide",
  show: "show",
  remove: "delete",
  use: "use",
  order: "order",
} as const;
export type CatalogAction = (typeof CATALOG_ACTIONS)[keyof typeof CATALOG_ACTIONS];

/** Why `ns catalog` refused a change, by the kind its verdict names. */
export const CATALOG_REFUSALS = {
  /** The name is not one a catalog can hold. */
  key: "key",
  /** Something is already at that place. */
  taken: "taken",
  /** The folder still holds something. */
  holds: "holds",
  /** Nothing of that folder is at the key. */
  missing: "missing",
  /** Any other reason; `detail` carries the command's words. */
  refused: "refused",
} as const;
export type CatalogRefusal = (typeof CATALOG_REFUSALS)[keyof typeof CATALOG_REFUSALS];

/** A fact the code reads from an entry beyond its heading: a shift's ending, a gate's match, an evidence check's files, min and type, a label's color, what a profile sets. */
export interface CatalogFact {
  readonly name: string;
  readonly value: string;
}

export interface CatalogEntry {
  /** The entry's path in its catalog's tree, such as `languages/php/laravel`. */
  readonly key: string;
  readonly title: string;
  /** What it is for: the words after the title in its heading. */
  readonly description: string;
  /** When to use it: the opening of its first section. */
  readonly when: string;
  /** What it checks or collects, as the code reads it. */
  readonly facts: readonly CatalogFact[];
  /** The source whose entry is in force. */
  readonly source: CatalogSource;
  /** The configured folder's own name, when the source is one. */
  readonly sourceLabel: string | null;
  /** Every project reads it; false for one the project keeps for itself or its rules bring. */
  readonly forAll: boolean;
  /** The sources whose entry at this key the one in force replaced. */
  readonly replaced: readonly CatalogSource[];
  /** The scopes that hide it. */
  readonly hiddenFor: readonly CatalogScope[];
  /** The entry's file, relative to the project when it is inside it. */
  readonly location: string;
}

export interface CatalogGroup {
  readonly key: string;
  readonly title: string;
  readonly description: string;
  /** The source that names the group. */
  readonly source: CatalogSource;
  /** Every source that holds this folder. */
  readonly heldBy: readonly CatalogSource[];
  readonly hiddenFor: readonly CatalogScope[];
}

/** Something the plugin reports about a catalog's folders; an entry with one is not in the tree. */
export interface CatalogProblem {
  /** The broken entry's key; null for a problem with a folder or a name. */
  readonly key: string | null;
  readonly source: CatalogSource | null;
  readonly location: string | null;
  /** The line of the file, from 1; null for a part the entry lacks. */
  readonly line: number | null;
  readonly text: string;
}

export interface Catalog {
  /** Such as `shifts`, `gates` or `priorities`. */
  readonly name: string;
  /** The names of the facts the code reads from an entry of this catalog. */
  readonly factNames: readonly string[];
  /** Whether a person sets the order of its entries; the entries come in that order. */
  readonly ordered: boolean;
  /** Whether an entry carries a ready item a plan can take. */
  readonly ready: boolean;
  readonly entries: readonly CatalogEntry[];
  readonly groups: readonly CatalogGroup[];
  readonly problems: readonly CatalogProblem[];
}

export interface CatalogsResponse {
  readonly catalogs: readonly Catalog[];
}

/** How a folder a project's settings name stands: its entries can be read, nothing is there, or it is no folder that opens. */
export const CATALOG_FOLDER_STANDINGS = { readable: "readable", missing: "missing", unreadable: "unreadable" } as const;
export type CatalogFolderStanding = (typeof CATALOG_FOLDER_STANDINGS)[keyof typeof CATALOG_FOLDER_STANDINGS];

/** A folder of more entries, as the settings name it. */
export interface CatalogFolder {
  /** Its path as the setting holds it: from the project's folder, in full, or from `~`. */
  readonly folder: string;
  readonly standing: CatalogFolderStanding;
  /** The entries in force that come from it. */
  readonly entries: readonly Pick<CatalogEntry, "key" | "title" | "description">[];
  /** What its files get wrong; an entry with a problem is not in the catalog. */
  readonly problems: readonly CatalogProblem[];
}

/** What is added to one catalog: for every project, or by one project's settings. */
export interface CatalogFoldersResponse {
  /** The project's setting that holds the folders, by its full name; null for every project's. */
  readonly setting: string | null;
  /** The folder the path of a folder or of the template starts from when it is not written in full. */
  readonly from: string;
  /** The first wins where two hold an entry at the same key. */
  readonly folders: readonly CatalogFolder[];
  /** The file a new entry starts from: the setting that names it, its path there, or null for the built-in one, and whether the file is there. */
  readonly template: { readonly setting: string | null; readonly file: string | null; readonly found: boolean };
}

/** What the person adds to one catalog in every project; a field left out stays. Each path is written in full or from `~`. */
export interface CatalogFoldersChange {
  readonly paths?: readonly string[];
  /** Null for the ready-made one. */
  readonly template?: string | null;
}

/** What a project keeps for itself. */
export const COPY_KINDS = { entry: "entry", folders: "folders", template: "template" } as const;
export type CopyKind = (typeof COPY_KINDS)[keyof typeof COPY_KINDS];

/** What becomes of it. */
export const COPY_FATES = {
  /** Every project reads the same already. */
  shared: "shared",
  /** It is written once for every project first. */
  gathered: "gathered",
  /** It says something else and stays the project's own. */
  own: "own",
} as const;
export type CopyFate = (typeof COPY_FATES)[keyof typeof COPY_FATES];

/** One thing a project keeps of the catalogs, which one set for every project makes unneeded or which differs from it. */
export interface CatalogCopy {
  readonly projectId: string;
  /** Its name in the project. */
  readonly id: string;
  readonly catalog: string;
  readonly kind: CopyKind;
  /** The entry's title, the folders one a line, or the template's file. */
  readonly title: string;
  /** The entry's file, from the project's folder; null for a setting. */
  readonly location: string | null;
  readonly fate: CopyFate;
  /** The project's repository brings it to the people who work on it. */
  readonly forTeam: boolean;
}

export interface CatalogCopiesResponse {
  readonly copies: readonly CatalogCopy[];
}

/** The copies to take out of their projects. */
export interface CatalogCopiesChoice {
  readonly copies: readonly Pick<CatalogCopy, "projectId" | "id">[];
}

/** One entry, open: its text as its file holds it, with the fields a form edits. */
export interface CatalogEntryDetail {
  readonly catalog: string;
  readonly entry: CatalogEntry;
  readonly text: string;
  /** What the text gets wrong, when the entry is broken. */
  readonly problems: readonly CatalogProblem[];
}

/** One change. Each action reads only the fields it needs. */
export interface CatalogChange {
  readonly action: CatalogAction;
  readonly scope: CatalogScope;
  /** The entry or folder the change is about; every action but `order` needs it. */
  readonly key?: string;
  /** order: every key, first to last; empty goes back to the order beneath. */
  readonly keys?: readonly string[];
  /** move, copy: the key it goes to. */
  readonly to?: string;
  /** move, delete: the key names a folder. */
  readonly folder?: boolean;
  /** folder, create, copy, save: the heading's title and description. */
  readonly title?: string;
  readonly description?: string;
  /** save: the facts the form set, by name. */
  readonly facts?: Readonly<Record<string, string>>;
  /** save: the entry's whole text. */
  readonly text?: string;
  /** use: the plan that takes the entry's ready item. */
  readonly plan?: string;
}

export interface CatalogChangeResult {
  /** What the command said it wrote. */
  readonly said: string;
  /** After a profile is saved: how many waiting plans, running shifts and paused shifts still hold the copy from before. Left out when none do. */
  readonly usesOld?: ProfileUsesOld;
}

/** How many plans and shifts still hold the copy from before a profile was saved. */
export interface ProfileUsesOld {
  /** Waiting plans whose copy is not the catalog entry now. */
  readonly plans: number;
  /** Running shifts whose copy is not the catalog entry now. */
  readonly runningShifts: number;
  /** Paused shifts whose copy is not the catalog entry now. */
  readonly pausedShifts: number;
}

/** One change Review shows: the setting or fact, its value now, and its value after apply. */
export interface ProfileReviewChange {
  /** The setting's or fact's name. */
  readonly name: string;
  /** The value the plan or shift holds now. */
  readonly now: string;
  /** The value it would hold after apply. */
  readonly after: string;
}

/** Whether Review lists a waiting plan, a running shift or a paused shift. */
export const PROFILE_REVIEW_KINDS = {
  plan: "plan",
  running: "running",
  paused: "paused",
} as const;
export type ProfileReviewKind = (typeof PROFILE_REVIEW_KINDS)[keyof typeof PROFILE_REVIEW_KINDS];

/** One plan or shift Review lists. Every target starts unticked. */
export interface ProfileReviewTarget {
  /** The project that holds it. */
  readonly projectId: string;
  /** `plan`, `running` or `paused`. */
  readonly kind: ProfileReviewKind;
  /** The plan's key or the shift's name. */
  readonly id: string;
  /** The title a person reads. */
  readonly title: string;
  /** What would change if the owner applied the profile here. */
  readonly changes: readonly ProfileReviewChange[];
  /** The names of what a person changed by hand, which apply keeps. */
  readonly kept: readonly string[];
  /** Always false until the owner ticks it. Running and paused shifts stand apart. */
  readonly ticked: boolean;
}

/** GET review: what applying the profile would change. */
export interface ProfileReview {
  /** The profile's key. */
  readonly profile: string;
  /** Waiting plans, then running shifts, then paused shifts. A shift that has ended is never listed. */
  readonly targets: readonly ProfileReviewTarget[];
}

/** One target the owner ticked. */
export interface ProfileApplyTarget {
  /** The project that holds it; left out when the route already names the project. */
  readonly projectId?: string;
  /** `plan`, `running` or `paused`. */
  readonly kind: ProfileReviewKind;
  /** The plan's key or the shift's name. */
  readonly id: string;
}

/** POST apply: the targets the owner ticked. */
export interface ProfileApply {
  /** The plans and shifts to write the profile into. */
  readonly targets: readonly ProfileApplyTarget[];
}

/** The body of a refused change (`catalog-refused`) and of a text that fails its check (`catalog-broken`). */
export interface CatalogRefusedBody {
  readonly error: string;
  readonly reason?: CatalogRefusal;
  readonly detail?: string;
  readonly problems?: readonly CatalogProblem[];
}

/** The catalog of profiles, and the profile Nightshift ships. */
export const PROFILES_CATALOG = "profiles" as const;
export const RECOMMENDED_PROFILE = "recommended" as const;

/** What a profile can pick, by the facts its entry holds: one entry of each of these catalogs. A fact it leaves out is the project's. */
export const PROFILE_PICKS = [
  { fact: "planItem", catalog: "plan-items" },
  { fact: "planContract", catalog: "plan-contracts" },
  { fact: "receipt", catalog: "receipts" },
  { fact: "morningReport", catalog: "morning-reports" },
  { fact: "gates", catalog: "gates" },
] as const;

/** The fact of a profile that says when the checks run: `never`, `once, at the end`, `after each item`, `after every 3 items` or `every 30 minutes`, with any number. */
export const PROFILE_CHECKS = "checks" as const;

/** What a profile keeps from the agent, beside what the project keeps: commands and text by a pattern, and folders by name. */
export const PROFILE_KEPT = ["forbiddenCommands", "neverCommitPatterns", "protectedDirs"] as const;

/** The permissions a profile can set, one fact per elevation category. */
export const PROFILE_PERMISSIONS = ["sudo", "containers", "global-packages", "daemons", "external-services"] as const;

/** The fact of a profile that lists the skills the shift's Coordinator works with, as `with SOURCE/KEY` for each. */
export const PROFILE_SKILLS = "skills" as const;

/** The fact of a profile that answers how the plan is brainstormed: `none`, or one or more of `edge-cases`, `pre-mortem`, `ordering` and `research`. */
export const PROFILE_BRAINSTORM = "brainstorming" as const;

/** The fact of a profile that answers evidence: `none`, `lines`, or `lines` with `check off`, `check report` or `check block`. */
export const PROFILE_EVIDENCE = "evidence" as const;

/** The fact of a profile that answers review: `none`, `after evidence` or `without evidence`, each optionally followed by who reviews. */
export const PROFILE_REVIEW = "review" as const;

/** The sections of a profile that belong to the plan. A section it leaves out stays as the project has it. */
export const PROFILE_PLAN = ["planItem", "planContract", "gates", PROFILE_SKILLS, PROFILE_BRAINSTORM, PROFILE_EVIDENCE, PROFILE_REVIEW] as const;

/** The sections of a profile that belong to the shift. A section it leaves out stays as the project has it. */
export const PROFILE_SHIFT = ["receipt", "morningReport", PROFILE_CHECKS, ...PROFILE_KEPT, ...PROFILE_PERMISSIONS] as const;

/** What a profile says of a permission: allowed, denied, or the project's own rule. */
export const PERMISSION_WORDS = { allow: "allow", deny: "deny", project: "project" } as const;
export type PermissionWord = (typeof PERMISSION_WORDS)[keyof typeof PERMISSION_WORDS];

/** One project and the profile its rules choose; null for none, so the recommended entries and its own permissions are in use. */
export interface ProfileUse {
  readonly id: string;
  readonly name: string;
  readonly profile: string | null;
  /** The profiles the project's own catalog holds, by key. At such a key it uses its own, never the person's or the shipped one. */
  readonly own: readonly string[];
}

export interface ProfileUsesResponse {
  readonly projects: readonly ProfileUse[];
}

/** The profile a project chooses, by its key; null for none. */
export interface ProfileChoice {
  readonly profile: string | null;
}

/** What the project's teammates lack of a profile, the profile itself last; empty when they have it, and when the project shares no catalogs. */
export interface ProfileReach {
  readonly teammatesLack: readonly { readonly catalog: string; readonly key: string; readonly title: string }[];
}

/** The profile to copy to the project, by its key, with the templates and checks it names that only the person has. */
export interface ProfileCopy {
  readonly profile: string;
}
