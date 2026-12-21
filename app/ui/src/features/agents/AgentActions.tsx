import { ACTION_KINDS } from "@contracts/catalog";
import { seatOf } from "@contracts/agents";
import { QUERY_KEYS } from "@core/constants";
import { SIGN_IN_AGENT, signInAgent } from "@shared/agents/sign-in";
import { TRY_AGENT, tryAgent } from "@shared/agents/try-agent";
import { requiredTextArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";

/** What a click and a conversation do with an agent, on every page. */
export const AgentActions = () => {
  const client = useQueryClient();
  useAction(
    () => ({
      descriptor: {
        key: TRY_AGENT,
        kind: ACTION_KINDS.write,
        description: "Try an agent with one tiny request and say what came back: ready, signed out, out of usage, or why not. It spends a little of the person's usage, so offer it first and run it only on their yes. Use it before a shift needs an agent whose sign-in cannot be read.",
        arguments: { type: "object", properties: { seat: { type: "string", description: "`host`, or `host model <id>` to try it on the model the shift will use." } }, required: ["seat"], additionalProperties: false },
      },
      run: async (args) => {
        const named = requiredTextArgument(args, "seat");
        const seat = seatOf(named);
        if (seat === null) throw new Error(`${named} names no agent`);
        const agent = await tryAgent(seat);
        client.setQueryData(QUERY_KEYS.agent(seat.host), agent);
        return { agent: agent.title, ...agent.lastTry, ...(agent.signInCommand === null ? {} : { signInCommand: agent.signInCommand }) };
      },
    }),
    [client],
  );
  useAction(
    () => ({
      descriptor: {
        key: SIGN_IN_AGENT,
        kind: ACTION_KINDS.write,
        description: "Start an agent's own sign-in, which opens the browser. The person signs in there; the app sees no password.",
        arguments: { type: "object", properties: { host: { type: "string", description: "The agent." } }, required: ["host"], additionalProperties: false },
      },
      personOnly: true,
      run: async (args) => {
        const host = requiredTextArgument(args, "host");
        const agent = await signInAgent(host);
        client.setQueryData(QUERY_KEYS.agent(host), agent);
        return { started: true };
      },
    }),
    [client],
  );
  return null;
};
