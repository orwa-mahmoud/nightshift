import type { AgentInfo } from "@contracts/agents";
import { AGENT_PATHS } from "@contracts/agents";
import type { UpdatesReport } from "@contracts/updates";
import { UPDATE_PATHS } from "@contracts/updates";
import { QUERY_KEYS } from "@core/constants";
import { MINUTE_MS } from "@core/time";
import { type QueryClient, useQuery } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { takeAnswer } from "../api/take-answer";

/** How often a window asks the app; the app itself looks outside only when its last answer is old. */
const ASK_AGAIN_MS = 60 * MINUTE_MS;

/** The catalog's actions behind every update button. */
export const UPDATE_ACTIONS = { check: "updates.check", screens: "updates.screens", plugin: "updates.plugin", automatic: "updates.automatic" } as const;

export const useUpdates = () =>
  useQuery({ queryKey: QUERY_KEYS.updates, queryFn: ({ signal }) => getJson<UpdatesReport>(UPDATE_PATHS.updates, signal), staleTime: ASK_AGAIN_MS, refetchInterval: ASK_AGAIN_MS });

/** How many things there are to update. */
export const waiting = (report: UpdatesReport): number => (report.screens.ready === null ? 0 : 1) + report.plugin.old.length;

const keep = (client: QueryClient, report: UpdatesReport): UpdatesReport => {
  takeAnswer(client, QUERY_KEYS.updates, report);
  return report;
};

export const lookNow = async (client: QueryClient): Promise<UpdatesReport> => keep(client, await sendJson<UpdatesReport>(UPDATE_PATHS.updates, "POST"));

/** The new screens show on the next page load. */
export const updateScreens = (): Promise<UpdatesReport> => sendJson<UpdatesReport>(UPDATE_PATHS.screens, "POST");

/** Updates the plugin in one agent, or in the account of it that `connection` names, through that agent's own command. */
export const updatePlugin = async (client: QueryClient, host: string, connection?: string): Promise<AgentInfo> => {
  const agent = await sendJson<AgentInfo>(AGENT_PATHS.plugin(host), "POST", connection === undefined ? {} : { connection });
  takeAnswer(client, QUERY_KEYS.agent(host), agent);
  keep(client, await getJson<UpdatesReport>(UPDATE_PATHS.updates));
  return agent;
};
