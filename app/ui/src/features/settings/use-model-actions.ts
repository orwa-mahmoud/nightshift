import type { AgentConnection, AgentInfo } from "@contracts/agents";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ModelPreferences, SettingsPatch, SettingsResponse } from "@contracts/settings";
import { MODEL_ROLES, modelConnectionKey } from "@contracts/settings";
import { toggled } from "@core/lists";
import { ordered, standingOf } from "@shared/agents/model-choices";
import { nearestTo } from "@shared/agents/offered-models";
import { connectionOf, isSetUp, useAgents } from "@shared/agents/use-agents";
import { enumOf, projectIdField, requiredTextArgument, textListArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { projectsQuery } from "@shared/projects/use-projects";
import { useSettings } from "@shared/settings/use-settings";
import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { choicesOf, contextOf, orderPatch, type Scope } from "./model-scope";

type Args = Readonly<Record<string, unknown>>;

/** The agent's connection a call names, or the default one when it names none; one that is not set up is refused with those that are. */
const connectionNamed = (agents: readonly AgentInfo[], args: Args): { readonly key: string; readonly connection: AgentConnection } => {
  const host = requiredTextArgument(args, "host");
  const agent = agents.find((each) => each.host === host);
  if (agent === undefined) throw new Error(`${host} has not said yet which models it has; try again in a moment`);
  const named = args.connection === undefined ? agent.defaultConnection : requiredTextArgument(args, "connection");
  const connection = connectionOf(agent, named);
  if (connection === undefined || !isSetUp(connection)) {
    const setUp = agent.connections.filter(isSetUp).map((each) => each.id).join(", ");
    throw new Error(`${host} has no connection ${named} that is set up; those set up are ${setUp}`);
  }
  return { key: modelConnectionKey(host, connection.id), connection };
};

/** Refuses a model the connection does not list, with those that could be meant. */
const checkListed = (key: string, { models }: AgentConnection, named: readonly string[]): void => {
  const unlisted = named.find((id) => !models.some((model) => model.id === id));
  if (unlisted === undefined) return;
  if (models.length === 0) throw new Error(`${key} lists no models`);
  throw new Error(`${key} does not list the model ${unlisted}; it lists ${nearestTo(models, unlisted, (model) => model.id).map((model) => model.id).join(", ")}`);
};

/** Whose order a call is about: one role's, one project's, or every picker's when it names neither. */
const scopeNamed = async (client: QueryClient, args: Args): Promise<Scope> => {
  const role = Object.values(MODEL_ROLES).find((each) => each === args.role);
  if (args.projectId === undefined) return role === undefined ? { kind: "all" } : { kind: "role", role };
  if (role !== undefined) throw new Error("name a role or a project, not both");
  const projectId = requiredTextArgument(args, "projectId");
  const { projects } = await client.fetchQuery(projectsQuery);
  if (!projects.some((project) => project.id === projectId)) {
    const listed = projects.map((project) => `${project.id} (${project.name})`).join(", ");
    throw new Error(`no project has the id ${projectId}; ${listed === "" ? "the app has no project yet" : `the projects are ${listed}`}`);
  }
  return { kind: "project", projectId };
};

/** The person's choices about models, as an agent changes them: their order, and which are listed and offered. */
export const useModelActions = (save: (patch: SettingsPatch) => Promise<SettingsResponse>): void => {
  const client = useQueryClient();
  const { agents } = useAgents();
  const preferences = useSettings().data?.settings.models;
  const latest = useRef<{ readonly agents: readonly AgentInfo[]; readonly preferences: ModelPreferences | undefined }>({ agents, preferences });
  useEffect(() => {
    latest.current = { agents, preferences };
  });
  const hosts = agents.filter((agent) => agent.installed).map((agent) => agent.host);
  const isKnown = preferences !== undefined && hosts.length > 0;
  const host = { type: "string", enum: enumOf(hosts), description: "The agent." } as const;
  const connection = { type: "string", description: "One of the agent's connections, by its id; left out, its default one." } as const;
  /** The choices as they stand when a call runs: a change made on choices never read would undo them. */
  const chosen = (): ModelPreferences => {
    const now = latest.current.preferences;
    if (now === undefined) throw new Error("the settings are still being read; try again in a moment");
    return now;
  };

  useAction(
    () => ({
      descriptor: {
        key: "models.order",
        kind: ACTION_KINDS.preference,
        description:
          "Set the order an agent's models are listed in wherever one is picked: in every place, or only for one role or one project. The models named come first, in the order given, and the rest follow as they stand. An empty list forgets the order that was set.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            host,
            connection,
            models: { type: "array", items: { type: "string" }, description: "The ids of the models to put first, in their order." },
            role: { type: "string", enum: Object.values(MODEL_ROLES), description: "Only where a model is picked for this role." },
            projectId: { ...projectIdField(), description: "Only where a model is picked for this project, by its id." },
          },
          required: ["host", "models"],
          additionalProperties: false,
        },
      },
      isAvailable: () => isKnown,
      run: async (args) => {
        const { key, connection: own } = connectionNamed(latest.current.agents, args);
        const first = [...new Set(textListArgument(args.models, "models"))];
        checkListed(key, own, first);
        const scope = await scopeNamed(client, args);
        const context = contextOf(scope);
        const idsIn = (choices: ModelPreferences) => ordered(own.models, choices, key, context).map((model) => model.id);
        const order = first.length === 0 ? null : [...first, ...idsIn(chosen()).filter((id) => !first.includes(id))];
        const { settings } = await save({ models: orderPatch(scope, key, order) });
        return { connection: key, order: idsIn(settings.models) };
      },
    }),
    [client, save, isKnown, hosts.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: "models.show",
        kind: ACTION_KINDS.preference,
        description:
          "Show or hide one of an agent's models where a model is picked, or turn it on or off for new choices. A hidden model keeps working where it is chosen; one turned off does too, and the app says it should be replaced.",
        arguments: {
          type: "object",
          properties: {
            host,
            connection,
            model: { type: "string", description: "The model, by its id." },
            shown: { type: "boolean", description: "Whether the lists show it." },
            offered: { type: "boolean", description: "Whether it is on for new choices." },
          },
          required: ["host", "model"],
          additionalProperties: false,
        },
      },
      isAvailable: () => isKnown,
      run: async (args) => {
        if (args.shown === undefined && args.offered === undefined) throw new Error("say whether the model is shown, offered, or both");
        const { key, connection: own } = connectionNamed(latest.current.agents, args);
        const model = requiredTextArgument(args, "model");
        checkListed(key, own, [model]);
        const { hidden, disabled } = choicesOf(chosen(), key);
        const { settings } = await save({
          models: {
            connections: {
              [key]: {
                ...(args.shown === undefined ? {} : { hidden: toggled(hidden, model, args.shown === false) }),
                ...(args.offered === undefined ? {} : { disabled: toggled(disabled, model, args.offered === false) }),
              },
            },
          },
        });
        return { connection: key, model, stands: standingOf(settings.models, key, model) };
      },
    }),
    [save, isKnown, hosts.join("|")],
  );
};
