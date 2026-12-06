export const THEME_MODES = { light: "light", dark: "dark", system: "system" } as const;
export type ThemeMode = (typeof THEME_MODES)[keyof typeof THEME_MODES];

export const DOCK_SIDES = { bottom: "bottom", top: "top", left: "left", right: "right" } as const;
export type DockSide = (typeof DOCK_SIDES)[keyof typeof DOCK_SIDES];

export const DOCK_VISIBILITY = { shown: "shown", collapsed: "collapsed", autoHide: "auto-hide" } as const;
export type DockVisibility = (typeof DOCK_VISIBILITY)[keyof typeof DOCK_VISIBILITY];

export const BACKGROUND_CHOICES = { shipped: "shipped", own: "own", none: "none" } as const;
export type BackgroundChoice = (typeof BACKGROUND_CHOICES)[keyof typeof BACKGROUND_CHOICES];

/** The person's own choices for the app. They live in their app folder, never in a project. */
/** The language choice that follows the browser instead of naming a language. */
export const FOLLOW_BROWSER_LANGUAGE = "browser";

export interface AppSettings {
  readonly theme: ThemeMode;
  /** A language folder's code, or null to follow the browser. */
  readonly language: string | null;
  readonly dock: { readonly side: DockSide; readonly visibility: DockVisibility };
  readonly background: BackgroundChoice;
}

export interface SettingsResponse {
  readonly settings: AppSettings;
  readonly hasOwnBackground: boolean;
}

export interface SettingsPatch {
  readonly theme?: ThemeMode;
  readonly language?: string | null;
  readonly dock?: Partial<AppSettings["dock"]>;
  readonly background?: BackgroundChoice;
}

export const SETTINGS_PATHS = {
  settings: "/api/settings",
  background: "/api/settings/background",
  clientErrors: "/api/client-errors",
} as const;

/** Image types and the largest file a person can set as their own background. */
export const BACKGROUND_IMAGE_TYPES = ["image/webp", "image/png", "image/jpeg"] as const;
export type BackgroundImageType = (typeof BACKGROUND_IMAGE_TYPES)[number];
export const BACKGROUND_MAX_BYTES = 15 * 1024 * 1024;

export interface ClientErrorReport {
  readonly message: string;
  readonly stack: string | null;
  readonly path: string;
}
