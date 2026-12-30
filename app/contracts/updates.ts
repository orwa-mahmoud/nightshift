/** An agent whose copy of the Nightshift plugin is older than the newest one known. */
export interface OldCopy {
  readonly host: string;
  /** The account whose settings hold the copy; null for the agent's own. */
  readonly connection: string | null;
  /** The agent's name as a person reads it. */
  readonly title: string;
  readonly version: string;
  /** True when the app can update it through the agent's own command. */
  readonly updatable: boolean;
}

export interface UpdatesReport {
  /** When the published versions were last read, in milliseconds since 1970; null when they never were. */
  readonly checkedAt: number | null;
  /** True when the last look failed; what follows is then from the one before. */
  readonly failed: boolean;
  /** The version of the core the app runs on. */
  readonly core: string;
  readonly screens: {
    /** The version the app serves; null when it serves none. */
    readonly version: string | null;
    /** A newer version that fits this core; null when there is none, or a person chose the version served. */
    readonly ready: string | null;
  };
  readonly plugin: {
    /** The newest version, published or in one of the agents; null when none is known. */
    readonly newest: string | null;
    readonly old: readonly OldCopy[];
  };
}

/** Reading answers from the last look, and looks again when that is due and the setting is on; posting looks now. */
export const UPDATE_PATHS = {
  updates: "/api/updates",
  /** Installs the newer screens and serves them from the next page load. */
  screens: "/api/updates/screens",
} as const;
