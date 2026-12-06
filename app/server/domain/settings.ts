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

/** Checks a patch field by field; anything unknown or out of range is refused with its name. */
export const parseSettingsPatch = (input: unknown): SettingsPatch => {
  const body = record(input);
  if (body === undefined) throw new InvalidSettingsError("body", input);
  const patch: { -readonly [K in keyof SettingsPatch]: SettingsPatch[K] } = {};
  for (const [key, value] of Object.entries(body)) {
    if (key === "theme") {
      if (!isOneOf(THEME_MODES, value)) throw new InvalidSettingsError(key, value);
      patch.theme = value;
    } else if (key === "language") {
      if (value !== null && (typeof value !== "string" || !LANGUAGE_CODE.test(value))) throw new InvalidSettingsError(key, value);
      patch.language = value;
    } else if (key === "background") {
      if (!isOneOf(BACKGROUND_CHOICES, value)) throw new InvalidSettingsError(key, value);
      patch.background = value;
    } else if (key === "dock") {
      const dock = record(value);
      if (dock === undefined) throw new InvalidSettingsError(key, value);
      const next: { side?: AppSettings["dock"]["side"]; visibility?: AppSettings["dock"]["visibility"] } = {};
      for (const [dockKey, dockValue] of Object.entries(dock)) {
        if (dockKey === "side" && isOneOf(DOCK_SIDES, dockValue)) next.side = dockValue;
        else if (dockKey === "visibility" && isOneOf(DOCK_VISIBILITY, dockValue)) next.visibility = dockValue;
        else throw new InvalidSettingsError(`dock.${dockKey}`, dockValue);
      }
      patch.dock = next;
    } else {
      throw new InvalidSettingsError(key, value);
    }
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
