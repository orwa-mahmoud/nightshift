import type { AgentInfo, Seat } from "@contracts/agents";
import { seatText } from "@contracts/agents";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ChangeSessionRequest, ChatSessionSummary } from "@contracts/chat";
import { useAgents } from "@shared/agents/use-agents";
import { effortsOf, takesEffort } from "@shared/agents/use-efforts";
import { useSeatAsked } from "@shared/agents/use-seat-asked";
import { enumOf, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { stopSession } from "@shared/chat/api";
import { useEffect, useRef } from "react";
import { onSession } from "./on-session";
import { seatChangeOf } from "./session-choice";

type Args = Readonly<Record<string, unknown>>;

/** One part of the seat asked for: the one named, else the one there is; an empty one is the default. */
const partOf = (named: unknown, now: string | null): string | undefined => {
  const part = named === undefined ? now : textArgument(named);
  return part === null || part === "" ? undefined : part;
};

/** The seat an agent asks for by the parts it names. The rest stay as they are, and another agent starts on its own defaults. */
const seatNamedBy = (session: ChatSessionSummary, args: Args, agents: readonly AgentInfo[]): Seat => {
  const host = partOf(args.host, session.host) ?? session.host;
  const now = host === session.host ? session : { connection: null, model: null, effort: null };
  const model = partOf(args.model, now.model);
  const effort = partOf(args.effort, now.effort);
  const seat: Seat = { host, ...(now.connection === null ? {} : { connection: now.connection }), ...(model === undefined ? {} : { model }) };
  if (effort === undefined) return seat;
  // An effort chosen for the model before goes with it when the next one does not take it.
  const isLeftBehind = args.effort === undefined && model !== partOf(undefined, now.model) && !takesEffort(effortsOf(agents, seat, "chat"), effort);
  return isLeftBehind ? seat : { ...seat, effort };
};

/** Lets an agent stop the open conversation's agent and change what the conversation runs on, as the composer does. */
export const useSessionActions = (session: ChatSessionSummary | null, working: boolean, move: (change: ChangeSessionRequest) => Promise<boolean>): void => {
  const { agents } = useAgents();
  const asked = useSeatAsked("chat");
  const latest = useRef({ agents, move });
  useEffect(() => {
    latest.current = { agents, move };
  });
  const id = session?.id ?? null;
  const hosts = agents.filter((agent) => agent.installed && agent.capabilities.chat).map((agent) => agent.host);

  useAction(
    () => ({
      descriptor: {
        key: "chat.stop",
        kind: ACTION_KINDS.write,
        description: "Stop the open conversation's agent in the middle of its turn. What it wrote so far stays, and the conversation goes on with the next message.",
        arguments: NO_ARGUMENTS,
        ...onSession(id),
      },
      isAvailable: () => id !== null && working,
      run: async () => {
        if (id === null) throw new Error("no conversation is open");
        await stopSession(id);
        return { stopped: true };
      },
    }),
    [id, working],
  );

  useAction(
    () => ({
      descriptor: {
        key: "chat.seat",
        kind: ACTION_KINDS.write,
        description:
          "Change what the open conversation runs on: its agent, its model or its effort. The conversation is kept. A part left out stays as it is, an empty model or effort goes back to the default, and another agent starts on its own default model. The answer says when the agent does not list the model, which may still run.",
        arguments: {
          type: "object",
          properties: {
            host: { type: "string", enum: enumOf(hosts), description: "The agent." },
            model: { type: "string", description: "A model of that agent, by its id; empty for the agent's default." },
            effort: { type: "string", description: "An effort the model takes; empty for the model's own." },
          },
          required: [],
          additionalProperties: false,
        },
        ...onSession(id),
      },
      isAvailable: () => session !== null,
      run: async (args) => {
        if (session === null) throw new Error("no conversation is open");
        if (args.host === undefined && args.model === undefined && args.effort === undefined) throw new Error("name the agent, the model or the effort to change");
        const { seat, note } = asked(seatNamedBy(session, args, latest.current.agents));
        const change = seatChangeOf(session, { host: seat.host, connection: seat.connection ?? null, model: seat.model ?? null, effort: seat.effort ?? null });
        const isNew = Object.keys(change).length > 0;
        const moved = isNew && (await latest.current.move(change));
        return {
          runsOn: seatText(seat),
          moved,
          ...(isNew && !moved ? { waits: "the conversation holds more than that model's window, so the person is asked whether to move it" } : {}),
          ...(note === null ? {} : { note }),
        };
      },
    }),
    [id, session?.host, session?.connection, session?.model, session?.effort, hosts.join("|"), asked],
  );
};
