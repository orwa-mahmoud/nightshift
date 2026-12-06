/** Every key the query cache uses, so a live event can mark exactly what it changed as stale. */
export const QUERY_KEYS = {
  projects: ["projects"],
  plugin: ["plugin"],
} as const;

export const NAMESPACES = {
  common: "common",
  projects: "projects",
} as const;
