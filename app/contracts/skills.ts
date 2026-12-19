/**
 * Skills: packages of instructions a character can be given. Each is a standard `SKILL.md`
 * package: a folder whose `SKILL.md` header names the skill's key and describes it, followed by its
 * instructions, with any files those instructions name beside it. Skills come from sources: the
 * person's own, which the app keeps in their app folder, and local libraries, folders the person
 * adds, which the app only reads. A key is unique within its source, so two libraries may hold
 * skills of the same name. The app never installs a skill on its own and never runs anything a
 * skill holds; customizing a library's skill makes a copy of the person's own and leaves the
 * library as it is.
 */

/** The source that holds the person's own skills. A library's id follows its folder, so adding the same folder again finds its skills again. */
export const PERSONAL_SKILL_SOURCE = "personal" as const;

export const SKILL_SOURCE_KINDS = { personal: "personal", library: "library" } as const;
export type SkillSourceKind = (typeof SKILL_SOURCE_KINDS)[keyof typeof SKILL_SOURCE_KINDS];

/** Whether a source's folder could be read: a library whose folder is gone is `missing`. */
export const SKILL_SOURCE_STATES = { ready: "ready", missing: "missing", unreadable: "unreadable" } as const;
export type SkillSourceState = (typeof SKILL_SOURCE_STATES)[keyof typeof SKILL_SOURCE_STATES];

/** A key: lowercase letters and digits, words joined by single hyphens. */
export const SKILL_KEY_PATTERN = /^[a-z0-9]+(-[a-z0-9]+)*$/;
export const SKILL_KEY_MAX = 64;
export const SKILL_DESCRIPTION_MAX = 1024;

/** A skill as its source identifies it. */
export interface SkillRef {
  readonly source: string;
  readonly key: string;
}

export interface SkillSource {
  readonly id: string;
  readonly name: string;
  readonly kind: SkillSourceKind;
  /** The folder its packages are read from. */
  readonly path: string;
  readonly state: SkillSourceState;
  /** Why it could not be read, when it could not; null otherwise. */
  readonly problem: string | null;
}

/** The library skill a skill of the person's own was customized from, as it was then. */
export interface SkillOrigin {
  readonly source: string;
  readonly sourceName: string;
  readonly key: string;
}

/** A skill as it is listed: everything but its instructions, which are read on their own. */
export interface SkillSummary extends SkillRef {
  readonly description: string;
  /** The package's folder: its `SKILL.md` and the files it names are there. */
  readonly folder: string;
  /** For a skill of the person's own customized from a library's; null otherwise. */
  readonly origin: SkillOrigin | null;
}

export interface Skill extends SkillSummary {
  readonly instructions: string;
}

/** A package in a source that cannot be offered, and why: an unreadable header, or a key two packages share. */
export interface SkillProblem {
  readonly source: string;
  readonly folder: string;
  readonly problem: string;
}

export interface SkillsResponse {
  /** The person's own source first, then each library in the order it was added. */
  readonly sources: readonly SkillSource[];
  readonly skills: readonly SkillSummary[];
  readonly problems: readonly SkillProblem[];
}

export interface SkillResponse {
  readonly skill: Skill;
}

/** A new skill of the person's own. Its key cannot change once it is made. */
export interface SkillDraft {
  readonly key: string;
  readonly description: string;
  readonly instructions: string;
}

/** A change to a skill of the person's own: each field named is set, the rest stay. */
export interface SkillChange {
  readonly description?: string;
  readonly instructions?: string;
}

/** A library's skill copied as one of the person's own, under `key`. */
export interface SkillCustomization extends SkillRef {
  readonly as: string;
}

/** A local folder of skill packages the person adds as a library. */
export interface SkillLibraryDraft {
  readonly name: string;
  readonly path: string;
}

export const SKILL_PATHS = {
  /** GET a `SkillsResponse`; POST a `SkillDraft` to make one of the person's own, answered with a `SkillResponse`. */
  skills: "/api/skills",
  /** GET a `SkillResponse`, with the instructions; PATCH a `SkillChange` to one of the person's own, answered with a `SkillResponse`. */
  skill: (source: string, key: string) => `/api/skills/${encodeURIComponent(source)}/${encodeURIComponent(key)}`,
  /** POST a `SkillCustomization`, answered with the new skill's `SkillResponse`. */
  customize: "/api/skills/customize",
  /** POST a `SkillLibraryDraft`, answered with the `SkillsResponse` after it. */
  libraries: "/api/skill-libraries",
  /** DELETE: the library is forgotten and its folder left as it is; answered with the `SkillsResponse` after it. */
  library: (id: string) => `/api/skill-libraries/${encodeURIComponent(id)}`,
} as const;
