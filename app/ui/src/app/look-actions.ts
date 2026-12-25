import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { BACKGROUND_CHOICES, CONTRASTS, CORNERS, DEFAULT_APPEARANCE, DENSITIES, FOLLOW_BROWSER_LANGUAGE, isAccentColor, isTextScale, MOTIONS, NAMED_COLORS, TEXT_SCALE, THEME_MODES, type AccentColor, type SettingsPatch } from "@contracts/settings";
import { LANGUAGES } from "@core/languages";
import { useAction } from "@shared/catalog/context";

type ChoiceField = "theme" | "corners" | "density" | "contrast" | "motion";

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

/** How the app looks and reads: its theme, language, background, colours, text size, corners, spacing, contrast and motion. */
export const useLookActions = (save: (patch: SettingsPatch) => Promise<unknown>, hasOwnBackground: boolean | undefined): void => {
  useChoiceAction("theme.set", "theme", THEME_MODES, "Use the light or dark theme, or follow the system.", save);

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
      run: async (args) => save({ language: args.language === FOLLOW_BROWSER_LANGUAGE ? null : String(args.language) }),
    }),
    [save],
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
        if (args.background === BACKGROUND_CHOICES.own && hasOwnBackground !== true) {
          throw new Error("no image of the person's own is saved yet");
        }
        return save({ background: args.background as (typeof BACKGROUND_CHOICES)[keyof typeof BACKGROUND_CHOICES] });
      },
    }),
    [save, hasOwnBackground],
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
        return save({ colors });
      },
    }),
    [save],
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
        return save({ textScale: args.textScale });
      },
    }),
    [save],
  );

  useChoiceAction("corners.set", "corners", CORNERS, "Make corners sharp, standard or round.", save);
  useChoiceAction("density.set", "density", DENSITIES, "Use compact, comfortable or spacious spacing.", save);
  useChoiceAction("contrast.set", "contrast", CONTRASTS, "Use standard or high contrast: solid panels, stronger edges and brighter secondary text.", save);
  useChoiceAction("motion.set", "motion", MOTIONS, "Animate as the system asks, or reduce motion everywhere in the app.", save);

  useAction(
    () => ({
      descriptor: {
        key: "appearance.reset",
        kind: ACTION_KINDS.preference,
        description: "Restore the original look: colours, text size, corners, spacing, contrast and motion. The theme, language, background and dock stay.",
        arguments: NO_ARGUMENTS,
      },
      run: async () => save({ ...DEFAULT_APPEARANCE }),
    }),
    [save],
  );
};
