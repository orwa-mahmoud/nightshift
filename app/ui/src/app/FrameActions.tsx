import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import {
  ASSISTANT_OFFSET_MAX,
  BACKGROUND_CHOICES,
  BLOCK_EDGES,
  CONTRASTS,
  CORNERS,
  DEFAULT_APPEARANCE,
  DENSITIES,
  DOCK_SIDES,
  DOCK_VISIBILITY,
  FOLLOW_BROWSER_LANGUAGE,
  INLINE_EDGES,
  isAccentColor,
  isAssistantPlace,
  isTextScale,
  MOTIONS,
  NAMED_COLORS,
  TEXT_SCALE,
  THEME_MODES,
  type AccentColor,
  type SettingsPatch,
} from "@contracts/settings";
import { LANGUAGES } from "@core/languages";
import { useAction, useCatalog } from "@shared/catalog/context";
import { useAskBefore, useSettings, useUpdateSettings } from "@shared/settings/use-settings";
import { useEffect } from "react";
import { useLocation, useNavigate } from "react-router";
import { NAV_ENTRIES } from "./nav";
import { usePersonActions } from "./person-actions";
import { useVoiceActions } from "./voice-actions";

/** How long an action waits for the screen to show what it changed. */
const SHOW_TIMEOUT_MS = 2_000;
const SHOW_STEP_MS = 10;

export const until = async (done: () => boolean, failure: string): Promise<void> => {
  // By the clock: a browser slows the timers of a tab nobody sees.
  const end = performance.now() + SHOW_TIMEOUT_MS;
  while (performance.now() < end) {
    if (done()) return;
    await new Promise((resolve) => setTimeout(resolve, SHOW_STEP_MS));
  }
  if (!done()) throw new Error(failure);
};

type ChoiceField = "corners" | "density" | "contrast" | "motion";

/** An action that sets one part of the look to one of its named choices. */
const useChoiceAction = (
  key: string,
  field: ChoiceField,
  choices: Readonly<Record<string, string>>,
  description: string,
  save: (patch: SettingsPatch) => Promise<unknown>,
): void => {
  useAction(
    () => ({
      descriptor: {
        key,
        kind: ACTION_KINDS.preference,
        description,
        arguments: {
          type: "object",
          properties: { [field]: { type: "string", enum: Object.values(choices), description: `The ${field}.` } },
          required: [field],
          additionalProperties: false,
        },
      },
      run: async (args) => save({ [field]: args[field] }),
    }),
    [key, field, choices, description, save],
  );
};

/**
 * The frame's own actions: go to a page, move or hide the dock, theme, language and the rest of the look.
 * The dock and the settings page call these same actions, so a click and an agent's call take one path.
 */
export const FrameActions = () => {
  const catalog = useCatalog();
  const navigate = useNavigate();
  const location = useLocation();
  const settings = useSettings();
  const update = useUpdateSettings();
  const current = settings.data?.settings;

  const askBefore = useAskBefore();
  useEffect(() => { catalog.setPolicy(askBefore); }, [catalog, askBefore]);

  useEffect(() => {
    catalog.setStateSource(() => ({
      path: location.pathname,
      theme: current?.theme ?? null,
      language: current?.language ?? null,
      dock: current ? { side: current.dock.side, visibility: current.dock.visibility } : null,
    }));
  }, [catalog, location.pathname, current]);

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
        const entry = NAV_ENTRIES.find((candidate) => candidate.id === args.page);
        if (entry === undefined) throw new Error(`no page ${String(args.page)}`);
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
      run: async (args) => update.mutateAsync({ dock: { side: args.side as (typeof DOCK_SIDES)[keyof typeof DOCK_SIDES] } }),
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
        update.mutateAsync({ dock: { visibility: args.visibility as (typeof DOCK_VISIBILITY)[keyof typeof DOCK_VISIBILITY] } }),
    }),
    [update.mutateAsync],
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
      run: async (args) => update.mutateAsync({ theme: args.theme as (typeof THEME_MODES)[keyof typeof THEME_MODES] }),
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
      run: async (args) => update.mutateAsync({ language: args.language === FOLLOW_BROWSER_LANGUAGE ? null : String(args.language) }),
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
        if (args.background === BACKGROUND_CHOICES.own && settings.data?.hasOwnBackground !== true) {
          throw new Error("no image of the person's own is saved yet");
        }
        return update.mutateAsync({ background: args.background as (typeof BACKGROUND_CHOICES)[keyof typeof BACKGROUND_CHOICES] });
      },
    }),
    [update.mutateAsync, settings.data?.hasOwnBackground],
  );

  useAction(
    () => ({
      descriptor: {
        key: "colors.set",
        kind: ACTION_KINDS.preference,
        description:
          "Set the app's main colour, which marks what is chosen and what to press, or its second colour, which joins it in bars and charts. Each is one of the ready-made colours by name or a #rrggbb colour.",
        arguments: {
          type: "object",
          properties: {
            primary: { type: "string", description: `The main colour: ${NAMED_COLORS.join(", ")}, or #rrggbb.` },
            secondary: { type: "string", description: `The second colour: ${NAMED_COLORS.join(", ")}, or #rrggbb.` },
          },
          required: [],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const colors: { primary?: AccentColor; secondary?: AccentColor } = {};
        for (const key of ["primary", "secondary"] as const) {
          const value = args[key];
          if (value === undefined) continue;
          const colour = typeof value === "string" ? value.toLowerCase() : value;
          if (!isAccentColor(colour)) throw new Error(`${key} must be one of ${NAMED_COLORS.join(", ")} or #rrggbb, not ${JSON.stringify(value)}`);
          colors[key] = colour;
        }
        if (colors.primary === undefined && colors.secondary === undefined) throw new Error("name a primary colour, a secondary colour, or both");
        return update.mutateAsync({ colors });
      },
    }),
    [update.mutateAsync],
  );

  useAction(
    () => ({
      descriptor: {
        key: "textScale.set",
        kind: ACTION_KINDS.preference,
        description: `Make all of the app's text smaller or larger, as a percent of its standard size, in steps of ${String(TEXT_SCALE.step)}.`,
        arguments: {
          type: "object",
          properties: { textScale: { type: "number", minimum: TEXT_SCALE.min, maximum: TEXT_SCALE.max, description: "The text size, in percent; 100 is standard." } },
          required: ["textScale"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        if (!isTextScale(args.textScale)) throw new Error(`textScale must be a whole step of ${String(TEXT_SCALE.step)} from ${String(TEXT_SCALE.min)} to ${String(TEXT_SCALE.max)}`);
        return update.mutateAsync({ textScale: args.textScale });
      },
    }),
    [update.mutateAsync],
  );

  useAction(
    () => ({
      descriptor: {
        key: "assistant.move",
        kind: ACTION_KINDS.preference,
        description:
          "Move the assistant's button: how far, in pixels, from the start or end side of the window, and from its top or bottom. Its panel opens beside it.",
        arguments: {
          type: "object",
          properties: {
            inline: { type: "string", enum: Object.values(INLINE_EDGES), description: "The side to measure from: start or end, in the reading direction." },
            inlineOffset: { type: "number", minimum: 0, maximum: ASSISTANT_OFFSET_MAX, description: "Pixels from that side." },
            block: { type: "string", enum: Object.values(BLOCK_EDGES), description: "The edge to measure from: top or bottom." },
            blockOffset: { type: "number", minimum: 0, maximum: ASSISTANT_OFFSET_MAX, description: "Pixels from that edge." },
          },
          required: ["inline", "inlineOffset", "block", "blockOffset"],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        if (!isAssistantPlace(args)) throw new Error("the place needs whole pixel offsets and a start or end side and a top or bottom edge");
        return update.mutateAsync({ assistantPlace: args });
      },
    }),
    [update.mutateAsync],
  );

  usePersonActions();
  useVoiceActions(update.mutateAsync);

  useChoiceAction("corners.set", "corners", CORNERS, "Make corners sharp, standard or round.", update.mutateAsync);
  useChoiceAction("density.set", "density", DENSITIES, "Use compact, comfortable or spacious spacing.", update.mutateAsync);
  useChoiceAction("contrast.set", "contrast", CONTRASTS, "Use standard or high contrast: solid panels, stronger edges and brighter secondary text.", update.mutateAsync);
  useChoiceAction("motion.set", "motion", MOTIONS, "Animate as the system asks, or reduce motion everywhere in the app.", update.mutateAsync);

  useAction(
    () => ({
      descriptor: {
        key: "appearance.reset",
        kind: ACTION_KINDS.preference,
        description: "Restore the original look: colours, text size, corners, spacing, contrast and motion. The theme, language, background and dock stay.",
        arguments: NO_ARGUMENTS,
      },
      run: async () => update.mutateAsync({ ...DEFAULT_APPEARANCE }),
    }),
    [update.mutateAsync],
  );

  return null;
};
