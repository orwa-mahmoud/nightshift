/** The column of the list that names the agent, which the bay opens the list narrowed by. */
export const AGENT_COLUMN = "agent";
/** How a list's address names the filter of a column. */
const FILTER_PREFIX = "f_";

/** The link to the list of sessions at `path`: of every agent, or of one. */
export const sessionsListPath = (path: string, agent?: string): string =>
  agent === undefined ? path : `${path}?${new URLSearchParams({ [`${FILTER_PREFIX}${AGENT_COLUMN}`]: agent }).toString()}`;
