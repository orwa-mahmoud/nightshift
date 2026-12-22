/**
 * A project's own copies of the files Nightshift ships, set beside the built-in ones, and the rules
 * that say what History cleanup keeps and drops. A copy stays as the person wrote it; the app
 * changes the history rules through the core, as `ns history-rules` does.
 */

export const TEMPLATE_PATHS = {
  /** GET: the history rules in use; POST a `HistoryRulesChange`: change them. Both answer a `HistoryRulesResponse`. */
  historyRules: "/api/projects/:projectId/history-rules",
} as const;

/** Which of a copy and its built-in file says a line. */
export const LINE_SIDES = { both: "both", own: "own", builtIn: "built-in" } as const;
export type LineSide = (typeof LINE_SIDES)[keyof typeof LINE_SIDES];

/** One line of a copy set beside its built-in file. */
export interface ComparedLine {
  readonly side: LineSide;
  readonly text: string;
}

/** How a copy stands against the built-in file it was made from. */
export const TEMPLATE_STANDINGS = {
  /** The built-in file is still the one it was made from, or the two say the same. */
  current: "current",
  /** The built-in file has changed since. */
  changed: "changed",
  /** Nightshift no longer has the file it was made from. */
  gone: "gone",
  /** The copy does not say which built-in version it was made from. */
  unmarked: "unmarked",
  /** No file can be read where the setting names one. */
  missing: "missing",
} as const;
export type TemplateStanding = (typeof TEMPLATE_STANDINGS)[keyof typeof TEMPLATE_STANDINGS];

/** A file of the person's own that a setting names. */
export interface OwnTemplate {
  readonly setting: string;
  /** Its path as the setting says it. */
  readonly named: string;
  readonly standing: TemplateStanding;
  /** The Nightshift version it was made from; null when it does not say. */
  readonly madeFrom: string | null;
  /** The built-in file it is set beside, below the plugin's folder; null when none is known. */
  readonly builtIn: string | null;
  /** Every line of the two, the copy's first where they part; empty when they say the same. */
  readonly difference: readonly ComparedLine[];
}

/** Where the history rules in use come from. */
export const HISTORY_RULES_SOURCES = { builtIn: "built-in", copy: "copy" } as const;
export type HistoryRulesSource = (typeof HISTORY_RULES_SOURCES)[keyof typeof HISTORY_RULES_SOURCES];

/** The project's own history rules. */
export interface HistoryRulesCopy extends OwnTemplate {
  /** Whether a reset removes the file: one the person keeps elsewhere stays. */
  readonly goesWithReset: boolean;
}

/** The project's extra history rules, followed on top of the ones in use: they win where the two disagree. */
export interface ExtraHistoryRules {
  /** Their file, below the project's folder. */
  readonly named: string;
  /** The rules, as Markdown. */
  readonly text: string;
}

export interface HistoryRules {
  readonly source: HistoryRulesSource;
  /** The file they are read from. */
  readonly file: string;
  /** The rules, as Markdown. */
  readonly text: string;
  /** The copy the setting names, also when it cannot be read and the built-in rules are used; null when it names none. */
  readonly copy: HistoryRulesCopy | null;
  /** Null when the project has none. */
  readonly extra: ExtraHistoryRules | null;
}

export interface HistoryRulesResponse {
  readonly rules: HistoryRules;
}

/** The changes to the history rules: save them as the project's own, use the built-in ones again, say the two were compared, or save the extra rules and take them away. */
export const HISTORY_RULES_ACTIONS = { save: "save", reset: "reset", seen: "seen", saveExtra: "save-extra", removeExtra: "remove-extra" } as const;
export type HistoryRulesAction = (typeof HISTORY_RULES_ACTIONS)[keyof typeof HISTORY_RULES_ACTIONS];

export interface HistoryRulesChange {
  readonly action: HistoryRulesAction;
  /** save: the rules in full; saveExtra: the extra rules, all of them. */
  readonly text?: string;
}
