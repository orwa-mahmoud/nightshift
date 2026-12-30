import type { AgentInfo } from "@contracts/agents";
import { AGENT_PATHS } from "@contracts/agents";
import { sendJson } from "../api/client";

/** The catalog action that signs an agent in; only the person's own click runs it. */
export const SIGN_IN_AGENT = "agent.sign-in";

/** Starts the agent's own sign-in, or that of the account `connection` names, which opens the browser, and answers with the agent as it stands then. */
export const signInAgent = (host: string, connection?: string) => sendJson<AgentInfo>(AGENT_PATHS.signIn(host), "POST", connection === undefined ? {} : { connection });
