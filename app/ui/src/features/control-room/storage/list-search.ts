/** The column of the list that names the agent, which the bay opens the list narrowed by. */
export const AGENT_COLUMN = "agent";
/** How the list's address names the filter of that column. */
const AGENT_FILTER = `f_${AGENT_COLUMN}`;

/** The link to the list of sessions at `path`: of every agent, or of one. */
export const sessionsListPath = (path: string, agent?: string): string =>
  agent === undefined ? path : `${path}?${new URLSearchParams({ [AGENT_FILTER]: agent }).toString()}`;
