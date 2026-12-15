import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { enumOf } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useUpdateSettings } from "@shared/settings/use-settings";
import { lookNow, UPDATE_ACTIONS, updatePlugin, updateScreens, useUpdates } from "@shared/updates/use-updates";
import { useQueryClient } from "@tanstack/react-query";

/** The actions behind the update buttons, on every screen. */
export const UpdateActions = () => {
  const client = useQueryClient();
  const updates = useUpdates().data;
  const settings = useUpdateSettings();
  const ready = updates?.screens.ready ?? null;
  const hosts = (updates?.plugin.old ?? []).filter((copy) => copy.updatable).map((copy) => copy.host);

  useAction(
    () => ({
      descriptor: {
        key: UPDATE_ACTIONS.check,
        kind: ACTION_KINDS.read,
        description: "Look up whether newer screens or a newer Nightshift plugin are published.",
        arguments: NO_ARGUMENTS,
      },
      run: async () => lookNow(client),
    }),
    [client],
  );

  useAction(
    () => ({
      descriptor: {
        key: UPDATE_ACTIONS.screens,
        kind: ACTION_KINDS.write,
        description: "Install the app's newer screens. They show once the page is loaded again.",
        arguments: NO_ARGUMENTS,
      },
      isAvailable: () => ready !== null,
      run: async () => (await updateScreens()).screens,
    }),
    [ready],
  );

  useAction(
    () => ({
      descriptor: {
        key: UPDATE_ACTIONS.plugin,
        kind: ACTION_KINDS.write,
        description: "Update an agent's older copy of the Nightshift plugin, through the agent's own plugin command.",
        arguments: {
          type: "object",
          properties: { host: { type: "string", enum: enumOf(hosts), description: "The agent." } },
          required: ["host"],
          additionalProperties: false,
        },
      },
      isAvailable: () => hosts.length > 0,
      run: async (args) => (await updatePlugin(client, String(args.host))).plugin,
    }),
    [client, hosts.join("|")],
  );

  useAction(
    () => ({
      descriptor: {
        key: UPDATE_ACTIONS.automatic,
        kind: ACTION_KINDS.preference,
        description: "Let the app look for newer versions by itself twice a day, or only when asked.",
        arguments: {
          type: "object",
          properties: { on: { type: "boolean", description: "Whether the app looks by itself." } },
          required: ["on"],
          additionalProperties: false,
        },
      },
      run: async (args) => settings.mutateAsync({ updateChecks: args.on === true }),
    }),
    [settings.mutateAsync],
  );

  return null;
};
