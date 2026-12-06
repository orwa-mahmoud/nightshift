/** Every key the query cache uses, so a live event can mark exactly what it changed as stale. */
export const QUERY_KEYS = {
  projects: ["projects"],
  plugin: ["plugin"],
  settings: ["settings"],
} as const;

/** Word files: one per feature area, plus `common`. */
export const NAMESPACES = {
  common: "common",
  projects: "projects",
  settings: "settings",
} as const;

export const LAYOUT = {
  /** Below this width the dock stays at the bottom. */
  phoneMaxWidth: 600,
  /** The pointer this close to the edge brings an auto-hidden dock back. */
  revealEdgePx: 8,
  contentMaxWidth: 1440,
} as const;

export const MOTION = {
  fastMs: 120,
  menuMs: 160,
} as const;
