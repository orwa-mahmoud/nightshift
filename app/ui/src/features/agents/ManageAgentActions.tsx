import type { AgentConnection, AgentInfo, AgentModel, ModelSettings } from "@contracts/agents";
import { CONNECTION_KINDS } from "@contracts/agents";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { modelConnectionKey } from "@contracts/settings";
import { agentNamed, checkListed, checkSetUp, connectionNamed, connectionsSaid } from "@shared/agents/named-agent";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";
import { isAdded, modelLabel, useAgents } from "@shared/agents/use-agents";
import { enumOf, noneNamed, requiredTextArgument, textListArgument, titled, wholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useEffect, useRef } from "react";
import { useNavigate } from "react-router";
import { removeModel, saveModel, setDefaultConnection } from "./api";
import { isWritten, takesEfforts } from "./model-rules";
import { useStoreAgent } from "./parts";
import { knownWords } from "./WordsPick";

type Args = Readonly<Record<string, unknown>>;

/** What a call can say of a model: the fields of the form the person fills in. */
const MODEL_FIELDS = {
  alias: { type: ["string", "null"], description: "The person's own name for it." },
  contextWindow: { type: ["integer", "null"], minimum: 1, description: "Its context window, in tokens." },
  capabilities: { type: ["array", "null"], items: { type: "string" }, description: "All it can do, from the capabilities the agent's models have." },
  efforts: { type: ["array", "null"], items: { type: "string" }, description: "Every effort level it takes, from those the agent's models take." },
} as const;

const connectionIn = (args: Args, agent: AgentInfo): AgentConnection => connectionNamed(agent, args.connection === undefined ? undefined : requiredTextArgument(args, "connection"));

/** The words a call gives a model, all of them known from the agents' own models; null, or none at all, goes back to what the agent says. */
const wordsIn = (args: Args, name: "capabilities" | "efforts", known: readonly string[]): readonly string[] | null => {
  if (args[name] === null) return null;
  const given = [...new Set(textListArgument(args[name], name))];
  const unknown = given.find((word) => !known.includes(word));
  if (unknown === undefined) return given.length === 0 ? null : given;
  const there = known.length === 0 ? "no agent lists any, and the person adds the first one on the agent's page" : `the agents' models have ${known.join(", ")}`;
  throw new Error(`${name} cannot hold ${unknown}; ${there}`);
};

/** Refuses effort levels for a model that cannot be given one. */
const checkEfforts = (agent: AgentInfo, model: AgentModel | undefined): void => {
  if (model !== undefined && model.carriedEffort !== null) throw new Error(`${model.id} carries its effort, ${model.carriedEffort}, in its name and takes no other`);
  if (!takesEfforts(agent)) throw new Error(`${agent.host} takes no effort level`);
};

/** What a call says of `model`, which is undefined while the agent does not list it; what the call leaves out stays as it is. */
const settingsIn = (args: Args, agent: AgentInfo, agents: readonly AgentInfo[], model: AgentModel | undefined): ModelSettings => {
  if (args.efforts != null) checkEfforts(agent, model);
  return {
    ...(args.alias === undefined ? {} : { alias: args.alias === null ? null : requiredTextArgument(args, "alias").trim() }),
    ...(args.contextWindow === undefined ? {} : { contextWindow: args.contextWindow === null ? null : wholeNumberArgument(args, "contextWindow") }),
    ...(args.capabilities === undefined ? {} : { capabilities: wordsIn(args, "capabilities", knownWords(agent, agents, (each) => each.capabilities)) }),
    ...(args.efforts === undefined ? {} : { efforts: wordsIn(args, "efforts", knownWords(agent, agents, (each) => each.efforts)) }),
  };
};

/** The model as the agent has it after a change; null once it is off the connection's list. */
const modelNow = (agent: AgentInfo, connection: string, model: string) => ({
  connection: modelConnectionKey(agent.host, connection),
  model: agent.connections.find((each) => each.id === connection)?.models.find((each) => each.id === model) ?? null,
});

/**
 * What an agent changes of the agents for the person, on every page: their models, and the connection
 * each runs on by default. Connections and their keys stay the person's own, so an agent only opens
 * their form.
 */
export const ManageAgentActions = () => {
  const { entries, agents } = useAgents();
  const store = useStoreAgent();
  const navigate = useNavigate();
  const latest = useRef(agents);
  useEffect(() => {
    latest.current = agents;
  });
  const hosts = entries.map((entry) => entry.host);
  const host = { type: "string", enum: enumOf(hosts), description: "The agent." } as const;
  const connection = { type: "string", description: "One of the agent's connections, by its id; left out, its default one." } as const;
  const isKnown = () => hosts.length > 0;
  const deps = [hosts.join("|")];

  useAction(
    () => ({
      descriptor: {
        key: "agent.model.add",
        kind: ACTION_KINDS.write,
        description: "Add a model the agent runs but does not list, so conversations, plans and schedules can pick it. The agent's own command must take the id as it is written.",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { host, connection, model: { type: "string", description: "The model's id: one word." }, ...MODEL_FIELDS }, required: ["host", "model"], additionalProperties: false },
      },
      isAvailable: isKnown,
      run: async (args) => {
        const agent = agentNamed(latest.current, requiredTextArgument(args, "host"));
        const { id, models } = connectionIn(args, agent);
        const model = requiredTextArgument(args, "model").trim();
        if (models.some((each) => each.id === model)) throw new Error(`${modelConnectionKey(agent.host, id)} has the model ${model} already; agent.model.change changes it`);
        const saved = await saveModel(agent.host, id, model, settingsIn(args, agent, latest.current, undefined));
        store(saved);
        return modelNow(saved, id, model);
      },
    }),
    deps,
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.model.change",
        kind: ACTION_KINDS.write,
        description: "Change what the app says of one of an agent's models: the person's name for it, its context window, what it can do and the effort levels it takes. What is left out stays, and null goes back to what the agent says.",
        arguments: NO_ARGUMENTS,
        jsonSchema: { type: "object", properties: { host, connection, model: { type: "string", description: "The model, by its id." }, ...MODEL_FIELDS }, required: ["host", "model"], additionalProperties: false },
      },
      isAvailable: isKnown,
      run: async (args) => {
        const agent = agentNamed(latest.current, requiredTextArgument(args, "host"));
        const own = connectionIn(args, agent);
        const model = requiredTextArgument(args, "model");
        checkListed(agent, own, [model]);
        const settings = settingsIn(args, agent, latest.current, own.models.find((each) => each.id === model));
        if (Object.keys(settings).length === 0) throw new Error(`name what to change of ${model}: ${Object.keys(MODEL_FIELDS).join(", ")}`);
        const saved = await saveModel(agent.host, own.id, model, settings);
        store(saved);
        return modelNow(saved, own.id, model);
      },
    }),
    deps,
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.model.remove",
        kind: ACTION_KINDS.write,
        description: "Take off a model the person added to an agent. For one the agent lists itself, forget the person's name for it and their settings; it stays listed as the agent describes it.",
        arguments: {
          type: "object",
          properties: { host, connection, model: { type: "string", description: "The model, by its id." } },
          required: ["host", "model"],
          additionalProperties: false,
        },
      },
      isAvailable: isKnown,
      run: async (args) => {
        const agent = agentNamed(latest.current, requiredTextArgument(args, "host"));
        const { id, models } = connectionIn(args, agent);
        const model = requiredTextArgument(args, "model");
        const written = models.filter(isWritten);
        if (!written.some((each) => each.id === model)) throw noneNamed(`model of the person's own on ${modelConnectionKey(agent.host, id)}`, model, written.map((each) => titled(each.id, modelLabel(each))));
        const saved = await removeModel(agent.host, id, model);
        store(saved);
        return modelNow(saved, id, model);
      },
    }),
    deps,
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.connection.setDefault",
        kind: ACTION_KINDS.write,
        description: "Choose the connection an agent runs on wherever a conversation, a plan or a schedule names none.",
        arguments: {
          type: "object",
          properties: { host, connection: { type: "string", description: "One of the agent's connections, by its id." } },
          required: ["host", "connection"],
          additionalProperties: false,
        },
      },
      isAvailable: isKnown,
      run: async (args) => {
        const agent = agentNamed(latest.current, requiredTextArgument(args, "host"));
        const chosen = connectionNamed(agent, requiredTextArgument(args, "connection"));
        if (chosen.id === agent.defaultConnection) return { agent: agent.host, defaultConnection: chosen.id };
        checkSetUp(agent, chosen);
        const saved = await setDefaultConnection(agent.host, chosen.id);
        store(saved);
        return { agent: saved.host, defaultConnection: saved.defaultConnection };
      },
    }),
    deps,
  );

  useAction(
    () => ({
      descriptor: {
        key: "agent.connection.ask",
        kind: ACTION_KINDS.navigate,
        description:
          "Open the form where the person adds a connection to an agent, its subscription or another API key, account, provider or address, or changes the name or the key of one they have. Only the person does that, since a connection holds a key: tell them so and open the form for them. Never ask for a key, and never take one in a conversation.",
        arguments: {
          type: "object",
          properties: { host, connection: { type: "string", description: "The API key or own connection to change, by its id; left out, the form is for a new one." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: isKnown,
      run: async (args) => {
        const named = args.connection === undefined ? null : requiredTextArgument(args, "connection");
        const at = requiredTextArgument(args, "host");
        if (named !== null) {
          const own = agentNamed(latest.current, at).connections.filter((each) => isAdded(each) && each.kind !== CONNECTION_KINDS.signIn);
          if (!own.some((each) => each.id === named)) throw noneNamed(`connection of the person's own on ${at}`, named, connectionsSaid(own));
        }
        await navigate(named === null ? AGENTS_PAGE_PATHS.add(at) : AGENTS_PAGE_PATHS.edit(at, named));
        return { opened: named === null ? "the form for a new connection" : `the form of the connection ${named}`, left: "the person fills it in and saves it" };
      },
    }),
    [...deps, navigate],
  );

  return null;
};
