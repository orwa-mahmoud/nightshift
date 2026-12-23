/** Names in the address the agent whose dialog is open. */
export const AGENT_PARAM = "agent";

/** Names in the address the connection whose form opens in that dialog; empty for the form of a new one. */
export const CONNECTION_PARAM = "connection";

/** The agents page, which other pages link to when an agent needs setting up. */
export const AGENTS_PAGE_PATHS = {
  all: "/agents",
  /** The page with one agent's dialog open. */
  one: (host: string) => `/agents?${new URLSearchParams({ [AGENT_PARAM]: host }).toString()}`,
  /** That dialog with the form of the person's own connection `id` open, or the form of a new one for null. */
  connection: (host: string, id: string | null) => `/agents?${new URLSearchParams({ [AGENT_PARAM]: host, [CONNECTION_PARAM]: id ?? "" }).toString()}`,
} as const;
