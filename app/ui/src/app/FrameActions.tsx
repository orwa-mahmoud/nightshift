import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { BACKGROUND_CHOICES, DOCK_SIDES, DOCK_VISIBILITY, FOLLOW_BROWSER_LANGUAGE, THEME_MODES } from "@contracts/settings";
import { LANGUAGES } from "@core/languages";
import { useAction, useCatalog } from "@shared/catalog/context";
import { useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { useEffect } from "react";
import { useLocation, useNavigate } from "react-router";
import { useFocusMode } from "./frame/focus-mode";
import { NAV_ENTRIES } from "./nav";

/**
 * The frame's own actions: go to a page, move or hide the dock, focus mode, theme and language.
 * The dock and the settings page call these same actions, so a click and an agent's call take one path.
 */
/** How long an action waits for the screen to show what it changed. */
const SHOW_TIMEOUT_MS = 2_000;
const SHOW_STEP_MS = 10;

const until = async (done: () => boolean, failure: string): Promise<void> => {
  for (let waited = 0; waited < SHOW_TIMEOUT_MS; waited += SHOW_STEP_MS) {
    if (done()) return;
    await new Promise((resolve) => setTimeout(resolve, SHOW_STEP_MS));
  }
  if (!done()) throw new Error(failure);
};

export const FrameActions = () => {
  const catalog = useCatalog();
  const navigate = useNavigate();
  const location = useLocation();
  const focus = useFocusMode();
  const settings = useSettings();
  const update = useUpdateSettings();
  const current = settings.data?.settings;

  useEffect(() => {
    catalog.setStateSource(() => ({
      path: location.pathname,
      focusMode: focus.active,
      theme: current?.theme ?? null,
      language: current?.language ?? null,
      dock: current ? { side: current.dock.side, visibility: current.dock.visibility } : null,
    }));
  }, [catalog, location.pathname, focus.active, current]);

  useAction(
    () => ({
      descriptor: {
        key: "app.go",
        kind: ACTION_KINDS.navigate,
        description: "Go to one of the app's pages.",
        arguments: {
          type: "object",
          properties: { page: { type: "string", enum: NAV_ENTRIES.map((entry) => entry.id), description: "The page to show." } },
          required: ["page"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const entry = NAV_ENTRIES.find((candidate) => candidate.id === args["page"]);
        if (entry === undefined) throw new Error(`no page ${String(args["page"])}`);
        await navigate(entry.path);
        // The call is done once the screen shows the page, so its receipt reports where things are.
        await until(() => catalog.state().path === entry.path, `the page ${entry.id} did not open`);
      },
    }),
    [navigate, catalog],
  );

  useAction(
    () => ({
      descriptor: {
        key: "dock.move",
        kind: ACTION_KINDS.preference,
        description: "Move the dock to an edge of the screen.",
        arguments: {
          type: "object",
          properties: { side: { type: "string", enum: Object.values(DOCK_SIDES), description: "The edge to put the dock on." } },
          required: ["side"],
          additionalProperties: false,
        },
      },
      run: async (args) => update.mutateAsync({ dock: { side: args["side"] as (typeof DOCK_SIDES)[keyof typeof DOCK_SIDES] } }),
    }),
    [update.mutateAsync],
  );

  useAction(
    () => ({
      descriptor: {
        key: "dock.visibility",
        kind: ACTION_KINDS.preference,
        description: "Show the dock, collapse it, or hide it until the pointer reaches its edge.",
        arguments: {
          type: "object",
          properties: {
            visibility: { type: "string", enum: Object.values(DOCK_VISIBILITY), description: "How the dock shows." },
          },
          required: ["visibility"],
          additionalProperties: false,
        },
      },
      run: async (args) =>
        update.mutateAsync({ dock: { visibility: args["visibility"] as (typeof DOCK_VISIBILITY)[keyof typeof DOCK_VISIBILITY] } }),
    }),
    [update.mutateAsync],
  );

  useAction(
    () => ({
      descriptor: { key: "focus.enter", kind: ACTION_KINDS.navigate, description: "Hide the dock to focus on the page.", arguments: NO_ARGUMENTS },
      isAvailable: () => !focus.active,
      run: () => focus.enter(),
    }),
    [focus.active, focus.enter],
  );

  useAction(
    () => ({
      descriptor: { key: "focus.exit", kind: ACTION_KINDS.navigate, description: "Leave focus mode and show the dock again.", arguments: NO_ARGUMENTS },
      isAvailable: () => focus.active,
      run: () => focus.exit(),
    }),
    [focus.active, focus.exit],
  );

  useAction(
    () => ({
      descriptor: {
        key: "theme.set",
        kind: ACTION_KINDS.preference,
        description: "Use the light or dark theme, or follow the system.",
        arguments: {
          type: "object",
          properties: { theme: { type: "string", enum: Object.values(THEME_MODES), description: "The theme." } },
          required: ["theme"],
          additionalProperties: false,
        },
      },
      run: async (args) => update.mutateAsync({ theme: args["theme"] as (typeof THEME_MODES)[keyof typeof THEME_MODES] }),
    }),
    [update.mutateAsync],
  );

  useAction(
    () => ({
      descriptor: {
        key: "language.set",
        kind: ACTION_KINDS.preference,
        description: "Show the app in one of its languages, or follow the browser.",
        arguments: {
          type: "object",
          properties: {
            language: {
              type: "string",
              enum: [FOLLOW_BROWSER_LANGUAGE, ...LANGUAGES.map((language) => language.code)],
              description: "A language code, or browser to follow the browser.",
            },
          },
          required: ["language"],
          additionalProperties: false,
        },
      },
      run: async (args) => update.mutateAsync({ language: args["language"] === FOLLOW_BROWSER_LANGUAGE ? null : String(args["language"]) }),
    }),
    [update.mutateAsync],
  );

  useAction(
    () => ({
      descriptor: {
        key: "background.set",
        kind: ACTION_KINDS.preference,
        description: "Use Nightshift's background image, the person's own image, or none, in light mode.",
        arguments: {
          type: "object",
          properties: {
            background: { type: "string", enum: Object.values(BACKGROUND_CHOICES), description: "The background." },
          },
          required: ["background"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        if (args["background"] === BACKGROUND_CHOICES.own && settings.data?.hasOwnBackground !== true) {
          throw new Error("no image of the person's own is saved yet");
        }
        return update.mutateAsync({ background: args["background"] as (typeof BACKGROUND_CHOICES)[keyof typeof BACKGROUND_CHOICES] });
      },
    }),
    [update.mutateAsync, settings.data?.hasOwnBackground],
  );

  return null;
};
