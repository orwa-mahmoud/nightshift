/** Names in the address the agent whose window is open. */
export const AGENT_PARAM = "agent";

/** Names in the address the connection of that agent the window is about; left out, its default one. */
export const CONNECTION_PARAM = "connection";

/** In the address while that connection's form is asked for. */
export const EDIT_PARAM = "edit";

/** In the address while the window that adds a connection is open: the agent it starts with, or empty for none. */
export const ADD_PARAM = "add";

const at = (params: Readonly<Record<string, string>>) => `/agents?${new URLSearchParams(params).toString()}`;

/** The agents page, which other pages link to when an agent needs setting up. */
export const AGENTS_PAGE_PATHS = {
  all: "/agents",
  /** The page with one agent's window open, on its connection `id` or its default one. */
  one: (host: string, id?: string) => at({ [AGENT_PARAM]: host, ...(id === undefined ? {} : { [CONNECTION_PARAM]: id }) }),
  /** That window with the form of the connection `id` open. */
  edit: (host: string, id: string) => at({ [AGENT_PARAM]: host, [CONNECTION_PARAM]: id, [EDIT_PARAM]: "" }),
  /** The page with the window that adds a connection to `host` open. */
  add: (host: string) => at({ [ADD_PARAM]: host }),
} as const;
