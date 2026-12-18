import type { AgentInfo, Seat } from "@contracts/agents";
import { AGENT_PATHS } from "@contracts/agents";
import { sendJson } from "../api/client";

/** The catalog action that tries an agent; a click and an agent run the same one. */
export const TRY_AGENT = "agent.try";

/** Tries an agent with one tiny request on a seat, and answers with the agent as it then stands. */
export const tryAgent = ({ host, connection, model, effort }: Seat) =>
  sendJson<AgentInfo>(AGENT_PATHS.try(host), "POST", { ...(connection === undefined ? {} : { connection }), ...(model === undefined ? {} : { model }), ...(effort === undefined ? {} : { effort }) });
