import { ACTION_KINDS } from "@contracts/catalog";
import type { Catalog, CatalogChange } from "@contracts/catalogs";
import { CATALOG_ACTIONS } from "@contracts/catalogs";
import { enumOf, noneNamed, projectIdField, textArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { NEW_PLAN_ARGUMENT, planMeant } from "../plans/plan-argument";
import { changeCatalog, refreshAfter } from "./api";
import { type CatalogPlace, scopesFor } from "./scopes";

/** Lets an agent browse and shape the catalogs of the open page through the app's actions, as the page does. `open` shows one of them, or one of its entries, and says whether it did: words not saved keep what is open until the person lets them go. */
export const useCatalogActions = (place: CatalogPlace, catalogs: readonly Catalog[], open: (catalog: string, key: string | null) => boolean): void => {
  const queryClient = useQueryClient();
  const opens = useRef(open);
  useEffect(() => {
    opens.current = open;
  });
  const names = catalogs.map((catalog) => catalog.name);
  const nameField = { type: "string", enum: enumOf(names), description: `The catalog: ${names.join(", ")}.` } as const;
  const scopes = scopesFor(place);
  const scopeField = { type: "string", enum: [...scopes], description: "Whose catalog the change writes: the person's own (me), read by every project, or a project's team folder (team) when a project is named." } as const;
  const keyField = { type: "string", description: "The entry's or folder's key: its path in the catalog, such as languages/php/laravel." } as const;
  const run = async (catalog: string, change: CatalogChange, project: CatalogPlace = place) => {
    const result = await changeCatalog(project, catalog, change);
    void refreshAfter(queryClient, project, change);
    return result;
  };
  /** Refuses a key the catalog `name` holds nothing at, saying which it holds. */
  const holding = (name: string, key: string): void => {
    const found = catalogs.find((catalog) => catalog.name === name);
    if (found === undefined) throw noneNamed("catalog", name, names);
    const held = [...found.entries.map((entry) => entry.key), ...found.groups.map((group) => group.key), ...found.problems.flatMap((problem) => problem.key ?? [])];
    if (!held.includes(key)) throw new Error(`the ${name} catalog holds nothing at ${key}; it holds ${held.length === 0 ? "nothing yet" : held.join(", ")}`);
  };
  const optional = (args: Readonly<Record<string, unknown>>, name: string) => (typeof args[name] === "string" && args[name] !== "" ? { [name]: args[name] } : {});
  const deps = [place, names.join("|")];
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.list",
        kind: ACTION_KINDS.read,
        description: "List one catalog as the open page shows it: every entry with its key, title, what it is for, its source (shipped, team, person) and whether it is hidden, and every folder.",
        arguments: { type: "object", properties: { catalog: nameField }, required: ["catalog"], additionalProperties: false },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        const found = catalogs.find((catalog) => catalog.name === args.catalog);
        if (found === undefined) throw noneNamed("catalog", String(args.catalog), names);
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
        description: "Show one catalog and, with a key, that entry. Profiles are shown in Settings, every other catalog on the catalogs page.",
        arguments: { type: "object", properties: { catalog: nameField, key: keyField }, required: ["catalog"], additionalProperties: false },
      },
      isAvailable: () => names.length > 0,
      run: (args) => {
        const key = textArgument(args.key);
        if (key !== "") holding(textArgument(args.catalog), key);
        if (!opens.current(textArgument(args.catalog), key === "" ? null : key)) throw new Error("the entry open now holds words the person has not saved, and the page asks them before it closes; ask them, then call this again");
      },
    }),
    [...deps, catalogs],
  );
  useAction(
    () => ({
      descriptor: {
        key: "catalogs.change",
        kind: ACTION_KINDS.write,
        description:
          "Change a catalog of the open page through ns catalog: make a folder, move or rename an entry or a folder, copy the entry in force into the team's or the person's catalog, start a new entry from the template, save an entry's text (checked first), hide or show an entry, put the priorities or the tags in order, or put a shift entry's ready item into a plan that waits, or with newPlan into a new one (use).",
        arguments: {
          type: "object",
          properties: {
            catalog: nameField,
            action: { type: "string", enum: Object.values(CATALOG_ACTIONS).filter((action) => action !== CATALOG_ACTIONS.remove), description: "The change to make." },
            scope: scopeField,
            key: keyField,
            to: { type: "string", description: "move, copy: the key it goes to." },
            folder: { type: "boolean", description: "move: the key names a folder." },
            title: { type: "string", description: "folder, new, copy, save: the heading's title." },
            description: { type: "string", description: "folder, new, copy, save: the words after the title." },
            text: { type: "string", description: "save: the entry's whole Markdown text." },
            keys: { type: "string", description: "order: every key, first to last, between commas." },
            plan: { type: "string", description: "use: the plan that takes the item, by its name." },
            newPlan: NEW_PLAN_ARGUMENT,
            projectId: { ...projectIdField(), description: "use: the project whose plan takes the item. Needed on the page of the catalogs every project reads." },
          },
          required: ["catalog", "action", "scope"],
          additionalProperties: false,
        },
      },
      isAvailable: () => names.length > 0,
      run: async (args) => {
        const action = Object.values(CATALOG_ACTIONS).find((candidate) => candidate === args.action && candidate !== CATALOG_ACTIONS.remove);
        const scope = scopes.find((candidate) => candidate === args.scope);
        if (action === undefined || scope === undefined) throw new Error("the change names no action or scope this catalog takes");
        const key = textArgument(args.key);
        if (action !== CATALOG_ACTIONS.order && key === "") throw new Error(`${action} needs the key of the entry or the folder`);
        const project = action === CATALOG_ACTIONS.use && textArgument(args.projectId) !== "" ? textArgument(args.projectId) : place;
        if (action === CATALOG_ACTIONS.use && project === null) throw new Error("use needs the projectId of the project whose plan takes the item");
        const plan = action === CATALOG_ACTIONS.use && project !== null ? await planMeant(queryClient, project, textArgument(args.plan), args.newPlan) : null;
        return run(textArgument(args.catalog), {
          action,
          scope,
          ...optional(args, "key"),
          ...optional(args, "to"),
          ...optional(args, "title"),
          ...optional(args, "description"),
          ...optional(args, "text"),
          ...(plan === null ? {} : { plan }),
          ...(typeof args.keys === "string" ? { keys: args.keys.split(",").map((key) => key.trim()).filter((key) => key !== "") } : {}),
          ...(args.folder === true ? { folder: true } : {}),
        }, project);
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
