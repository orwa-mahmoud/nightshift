import type { AppSettings, SettingsPatch } from "../../contracts/settings.js";
import { BACKGROUND_CHOICES, CONTRASTS, CORNERS, DEFAULT_APPEARANCE, DEFAULT_ASSISTANT_PLACE, DENSITIES, DOCK_SIDES, DOCK_VISIBILITY, isAccentColor, isAssistantPlace, isTextScale, MOTIONS, THEME_MODES } from "../../contracts/settings.js";

export const DEFAULT_SETTINGS: AppSettings = {
  theme: THEME_MODES.system,
  language: null,
  dock: { side: DOCK_SIDES.bottom, visibility: DOCK_VISIBILITY.shown },
  background: BACKGROUND_CHOICES.shipped,
  assistantPlace: DEFAULT_ASSISTANT_PLACE,
  ...DEFAULT_APPEARANCE,
};

/** A language code as its folder is named: letters, digits and hyphens, such as `en` or `zh-TW`. */
const LANGUAGE_CODE = /^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$/;

const isOneOf = <T extends string>(values: Readonly<Record<string, T>>, value: unknown): value is T =>
  typeof value === "string" && (Object.values(values) as string[]).includes(value);

export class InvalidSettingsError extends Error {
  constructor(readonly field: string, readonly value: unknown) {
    super(`settings field ${field} cannot be ${JSON.stringify(value)}`);
    this.name = "InvalidSettingsError";
  }
}

const record = (value: unknown): Readonly<Record<string, unknown>> | undefined =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;

type MutablePatch = { -readonly [K in keyof SettingsPatch]: SettingsPatch[K] };

const parseDock = (value: unknown): NonNullable<SettingsPatch["dock"]> => {
  const dock = record(value);
  if (dock === undefined) throw new InvalidSettingsError("dock", value);
  const next: { side?: AppSettings["dock"]["side"]; visibility?: AppSettings["dock"]["visibility"] } = {};
  for (const [key, field] of Object.entries(dock)) {
    if (key === "side" && isOneOf(DOCK_SIDES, field)) next.side = field;
    else if (key === "visibility" && isOneOf(DOCK_VISIBILITY, field)) next.visibility = field;
    else throw new InvalidSettingsError(`dock.${key}`, field);
  }
  return next;
};

const parseColors = (value: unknown): NonNullable<SettingsPatch["colors"]> => {
  const colors = record(value);
  if (colors === undefined) throw new InvalidSettingsError("colors", value);
  const next: { primary?: AppSettings["colors"]["primary"]; secondary?: AppSettings["colors"]["secondary"] } = {};
  for (const [key, field] of Object.entries(colors)) {
    if (key === "primary" && isAccentColor(field)) next.primary = field;
    else if (key === "secondary" && isAccentColor(field)) next.secondary = field;
    else throw new InvalidSettingsError(`colors.${key}`, field);
  }
  return next;
};

/** Each field a patch may carry, and how its value is checked and set. */
const FIELDS = new Map<string, (value: unknown, patch: MutablePatch) => void>([
  [
    "theme",
    (value, patch) => {
      if (!isOneOf(THEME_MODES, value)) throw new InvalidSettingsError("theme", value);
      patch.theme = value;
    },
  ],
  [
    "language",
    (value, patch) => {
      if (value !== null && (typeof value !== "string" || !LANGUAGE_CODE.test(value))) throw new InvalidSettingsError("language", value);
      patch.language = value;
    },
  ],
  [
    "background",
    (value, patch) => {
      if (!isOneOf(BACKGROUND_CHOICES, value)) throw new InvalidSettingsError("background", value);
      patch.background = value;
    },
  ],
  [
    "dock",
    (value, patch) => {
      patch.dock = parseDock(value);
    },
  ],
  [
    "assistantPlace",
    (value, patch) => {
      if (!isAssistantPlace(value)) throw new InvalidSettingsError("assistantPlace", value);
      patch.assistantPlace = value;
    },
  ],
  [
    "colors",
    (value, patch) => {
      patch.colors = parseColors(value);
    },
  ],
  [
    "textScale",
    (value, patch) => {
      if (!isTextScale(value)) throw new InvalidSettingsError("textScale", value);
      patch.textScale = value;
    },
  ],
  [
    "corners",
    (value, patch) => {
      if (!isOneOf(CORNERS, value)) throw new InvalidSettingsError("corners", value);
      patch.corners = value;
    },
  ],
  [
    "density",
    (value, patch) => {
      if (!isOneOf(DENSITIES, value)) throw new InvalidSettingsError("density", value);
      patch.density = value;
    },
  ],
  [
    "contrast",
    (value, patch) => {
      if (!isOneOf(CONTRASTS, value)) throw new InvalidSettingsError("contrast", value);
      patch.contrast = value;
    },
  ],
  [
    "motion",
    (value, patch) => {
      if (!isOneOf(MOTIONS, value)) throw new InvalidSettingsError("motion", value);
      patch.motion = value;
    },
  ],
]);

/** Checks a patch field by field; anything unknown or out of range is refused with its name. */
export const parseSettingsPatch = (input: unknown): SettingsPatch => {
  const body = record(input);
  if (body === undefined) throw new InvalidSettingsError("body", input);
  const patch: MutablePatch = {};
  for (const [key, value] of Object.entries(body)) {
    const set = FIELDS.get(key);
    if (set === undefined) throw new InvalidSettingsError(key, value);
    set(value, patch);
  }
  return patch;
};

export const applySettingsPatch = (current: AppSettings, patch: SettingsPatch): AppSettings => ({
  theme: patch.theme ?? current.theme,
  language: patch.language === undefined ? current.language : patch.language,
  dock: { ...current.dock, ...patch.dock },
  background: patch.background ?? current.background,
  assistantPlace: patch.assistantPlace ?? current.assistantPlace,
  colors: { ...current.colors, ...patch.colors },
  textScale: patch.textScale ?? current.textScale,
  corners: patch.corners ?? current.corners,
  density: patch.density ?? current.density,
  contrast: patch.contrast ?? current.contrast,
  motion: patch.motion ?? current.motion,
});

/**
 * Reads stored settings, keeping every valid field. A field that is no longer valid falls back to
 * its default and is named in `dropped`, so the caller can say so.
 */
export const settingsFromStored = (stored: unknown): { settings: AppSettings; dropped: string[] } => {
  const body = record(stored);
  if (body === undefined) return { settings: DEFAULT_SETTINGS, dropped: stored === undefined ? [] : ["body"] };
  let settings = DEFAULT_SETTINGS;
  const dropped: string[] = [];
  for (const [key, value] of Object.entries(body)) {
    try {
      settings = applySettingsPatch(settings, parseSettingsPatch({ [key]: value }));
    } catch (error) {
      if (!(error instanceof InvalidSettingsError)) throw error;
      dropped.push(error.field);
    }
  }
  return { settings, dropped };
};
