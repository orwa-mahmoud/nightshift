import type { AppSettings, SettingsPatch } from "../../contracts/settings.js";
import { BACKGROUND_CHOICES, DOCK_SIDES, DOCK_VISIBILITY, THEME_MODES } from "../../contracts/settings.js";

export const DEFAULT_SETTINGS: AppSettings = {
  theme: THEME_MODES.system,
  language: null,
  dock: { side: DOCK_SIDES.bottom, visibility: DOCK_VISIBILITY.shown },
  background: BACKGROUND_CHOICES.shipped,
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
