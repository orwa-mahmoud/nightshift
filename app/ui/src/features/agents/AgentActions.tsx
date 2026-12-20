import { ACTION_KINDS } from "@contracts/catalog";
import { seatOf } from "@contracts/agents";
import { QUERY_KEYS } from "@core/constants";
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
  return null;
};
