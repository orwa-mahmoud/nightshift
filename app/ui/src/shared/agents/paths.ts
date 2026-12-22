/** Names in the address the agent whose dialog is open. */
export const AGENT_PARAM = "agent";

/** The agents page, which other pages link to when an agent needs setting up. */
export const AGENTS_PAGE_PATHS = {
  all: "/agents",
  /** The page with one agent's dialog open. */
  one: (host: string) => `/agents?${new URLSearchParams({ [AGENT_PARAM]: host }).toString()}`,
} as const;
