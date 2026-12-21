import { ACTION_KINDS } from "@contracts/catalog";
import type { Catalog, CatalogChange } from "@contracts/catalogs";
import { CATALOG_ACTIONS } from "@contracts/catalogs";
import { enumOf, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { changeCatalog, refreshCatalogs } from "./api";
import type { CatalogPlace } from "./tree";
import { scopesFor } from "./tree";

/** Lets an agent browse and shape the catalogs through the app's actions, as the page does. */
export const useCatalogActions = (place: CatalogPlace, catalogs: readonly Catalog[], show: (name: string) => void, open: (key: string | null) => void): void => {
  const queryClient = useQueryClient();
  const names = catalogs.map((catalog) => catalog.name);
  const nameField = { type: "string", enum: enumOf(names), description: "The catalog: shifts, evidence, gates, edge-cases, receipts, plan-items, plan-contracts, morning-reports, profiles, priorities or tags." } as const;
  const scopes = scopesFor(place);
  const scopeField = { type: "string", enum: [...scopes], description: "Whose catalog the change writes: the person's own (me), read by every project, or a project's team folder (team) when a project is named." } as const;
  const keyField = { type: "string", description: "The entry's or folder's key: its path in the catalog, such as languages/php/laravel." } as const;
  const run = async (catalog: string, change: CatalogChange) => {
    const result = await changeCatalog(place, catalog, change);
    void refreshCatalogs(queryClient);
    return result;
  };
  const optional = (args: Readonly<Record<string, unknown>>, name: string) => (typeof args[name] === "string" && args[name] !== "" ? { [name]: args[name] } : {});
  const deps = [place, names.join("|")];
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.list",
        kind: ACTION_KINDS.read,
        description: "List one catalog as the catalogs page shows it for its project: every entry with its key, title, what it is for, its source (shipped, team, person) and whether it is hidden, and every folder.",
        arguments: { type: "object", properties: { catalog: nameField }, required: ["catalog"], additionalProperties: false },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        const found = catalogs.find((catalog) => catalog.name === args.catalog);
        if (found === undefined) throw new Error(`no catalog ${String(args.catalog)}`);
        return {
          entries: found.entries.map((entry) => ({ key: entry.key, title: entry.title, description: entry.description, source: entry.source, hiddenFor: entry.hiddenFor })),
          folders: found.groups.map((group) => ({ key: group.key, title: group.title, heldBy: group.heldBy })),
          problems: found.problems,
        };
      },
    }),
    [...deps, catalogs],
  );
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.open",
        kind: ACTION_KINDS.navigate,
        description: "Show one catalog on the catalogs page and, with a key, open that entry in the full view.",
        arguments: { type: "object", properties: { catalog: nameField, key: keyField }, required: ["catalog"], additionalProperties: false },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        show(textArgument(args.catalog));
        open(typeof args.key === "string" && args.key !== "" ? args.key : null);
      },
    }),
    deps,
  );
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.change",
        kind: ACTION_KINDS.write,
        description:
          "Change a catalog shown on the catalogs page through ns catalog: make a folder, move or rename an entry or a folder, copy the entry in force into the team's or the person's catalog, start a new entry from the template, save an entry's text (checked first), hide or show an entry, put the priorities or the tags in order, or put a shift entry's ready item into a plan (use).",
        arguments: {
          type: "object",
          properties: {
            catalog: nameField,
            action: { type: "string", enum: Object.values(CATALOG_ACTIONS).filter((action) => action !== CATALOG_ACTIONS.remove), description: "The change to make." },
            scope: scopeField,
            key: keyField,
            to: { type: "string", description: "move, copy: the key it goes to." },
            folder: { type: "boolean", description: "move: the key names a folder." },
            title: { type: "string", description: "folder, save: the heading's title." },
            description: { type: "string", description: "folder, save: the words after the title." },
            text: { type: "string", description: "save: the entry's whole Markdown text." },
            keys: { type: "string", description: "order: every key, first to last, between commas." },
            plan: { type: "string", description: "use: the plan that takes the item." },
          },
          required: ["catalog", "action", "scope", "key"],
          additionalProperties: false,
        },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        const action = Object.values(CATALOG_ACTIONS).find((candidate) => candidate === args.action && candidate !== CATALOG_ACTIONS.remove);
        const scope = scopes.find((candidate) => candidate === args.scope);
        if (action === undefined || scope === undefined) throw new Error("the change names no action or scope this catalog takes");
        return run(textArgument(args.catalog), {
          action,
          scope,
          key: textArgument(args.key),
          ...optional(args, "to"),
          ...optional(args, "title"),
          ...optional(args, "description"),
          ...optional(args, "text"),
          ...optional(args, "plan"),
          ...(typeof args.keys === "string" ? { keys: args.keys.split(",").map((key) => key.trim()).filter((key) => key !== "") } : {}),
          ...(args.folder === true ? { folder: true } : {}),
        });
      },
    }),
    deps,
  );
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.delete",
        kind: ACTION_KINDS.destructive,
        description: "Delete the team's or the person's entry at a key, or an empty folder. An entry that ships with Nightshift cannot be deleted: hide it with catalogs.change.",
        arguments: {
          type: "object",
          properties: { catalog: nameField, scope: scopeField, key: keyField, folder: { type: "boolean", description: "The key names a folder." } },
          required: ["catalog", "scope", "key"],
          additionalProperties: false,
        },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        const scope = scopes.find((candidate) => candidate === args.scope);
        if (scope === undefined) throw new Error("the scope is team or me");
        return run(textArgument(args.catalog), { action: CATALOG_ACTIONS.remove, scope, key: textArgument(args.key), ...(args.folder === true ? { folder: true } : {}) });
      },
    }),
    deps,
  );
};
